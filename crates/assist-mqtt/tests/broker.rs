//! The link against a small fake broker built from rumqttc's own packet types: it comes
//! online, announces a button, runs the pipe when the button is pressed, and turns a fact
//! topic into a fact.

// Test-only file: helpers fail the test on any error.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use assist_core::config::MqttConfig;
use assist_core::facts::{Facts, Value};
use assist_mqtt::Hub;
use bytes::BytesMut;
use rumqttc::{
    ConnAck, ConnectReturnCode, Packet, PingResp, PubAck, Publish, QoS, SubAck, SubscribeReasonCode,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Accepts one client; reports what it publishes and sends it `to_client` once it
/// subscribed.
async fn broker(
    listener: TcpListener,
    published: mpsc::Sender<(String, String)>,
    to_client: Vec<Publish>,
) {
    let (mut socket, _) = listener.accept().await.unwrap();
    let mut buffer = BytesMut::new();
    let mut pending = Some(to_client);
    loop {
        let packet = loop {
            match Packet::read(&mut buffer, 1 << 20) {
                Ok(packet) => break packet,
                Err(_) => {
                    let mut chunk = [0u8; 4096];
                    let n = socket.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buffer.extend_from_slice(&chunk[..n]);
                }
            }
        };
        let mut reply = BytesMut::new();
        match packet {
            Packet::Connect(_) => {
                ConnAck::new(ConnectReturnCode::Success, false)
                    .write(&mut reply)
                    .unwrap();
            }
            Packet::Subscribe(subscribe) => {
                let codes = subscribe
                    .filters
                    .iter()
                    .map(|_| SubscribeReasonCode::Success(QoS::AtMostOnce))
                    .collect();
                SubAck::new(subscribe.pkid, codes)
                    .write(&mut reply)
                    .unwrap();
                if subscribe
                    .filters
                    .iter()
                    .any(|f| f.path.starts_with("home/"))
                {
                    for publish in pending.take().unwrap_or_default() {
                        publish.write(&mut reply).unwrap();
                    }
                }
            }
            Packet::Publish(publish) => {
                if publish.qos == QoS::AtLeastOnce {
                    PubAck::new(publish.pkid).write(&mut reply).unwrap();
                }
                let payload = String::from_utf8_lossy(&publish.payload).into_owned();
                let _ = published.send((publish.topic, payload)).await;
            }
            Packet::PingReq => {
                PingResp.write(&mut reply).unwrap();
            }
            _ => {}
        }
        if !reply.is_empty() {
            socket.write_all(&reply).await.unwrap();
        }
    }
}

#[tokio::test]
async fn home_assistant_sees_a_button_and_pressing_it_runs_the_pipe() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, mut published) = mpsc::channel(64);
    let presses = vec![
        Publish::new("assist/test/run/backup", QoS::AtMostOnce, "PRESS"),
        Publish::new("home/kitchen/temp", QoS::AtMostOnce, "21.5"),
    ];
    tokio::spawn(broker(listener, tx, presses));

    let ran = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&ran);
    let hub = Hub {
        facts: Facts::default(),
        pipes: vec!["backup".to_owned()],
        run_pipe: Arc::new(move |pipe: &str| log.lock().unwrap().push(pipe.to_owned())),
        devices: Arc::new(Vec::new),
    };
    let config = MqttConfig {
        enabled: true,
        host: "127.0.0.1".to_owned(),
        port,
        facts: vec!["home/+/temp".to_owned()],
        ..MqttConfig::default()
    };
    let stop = CancellationToken::new();
    let facts = hub.facts.clone();
    let link = tokio::spawn(assist_mqtt::run(
        config,
        "test".to_owned(),
        None,
        hub,
        stop.clone(),
    ));

    let mut seen = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while ran.lock().unwrap().is_empty() || facts.get("mqtt.home.kitchen.temp").is_none() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out; published {seen:?}"
        );
        let wait = tokio::time::Instant::now() + Duration::from_millis(200);
        if let Ok(Some(message)) = tokio::time::timeout_at(wait, published.recv()).await {
            seen.push(message);
        }
    }
    while let Ok(message) = published.try_recv() {
        seen.push(message);
    }
    assert!(
        seen.contains(&("assist/test/status".to_owned(), "online".to_owned())),
        "{seen:?}"
    );
    assert!(
        seen.iter()
            .any(|(t, _)| t == "homeassistant/button/assist_test/backup/config"),
        "{seen:?}"
    );
    assert_eq!(*ran.lock().unwrap(), ["backup"]);
    assert_eq!(
        facts.get("mqtt.home.kitchen.temp"),
        Some(Value::Number(21.5))
    );

    stop.cancel();
    let _ = tokio::time::timeout(Duration::from_secs(5), link).await;
}
