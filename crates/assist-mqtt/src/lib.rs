//! MQTT and Home Assistant (PLAN.md Phase 9): the daemon connects to the owner's broker
//! and announces itself through Home Assistant's MQTT discovery. Saved pipes marked
//! `unattended` become buttons; this computer's battery and charging state and each paired
//! device's online state become sensors. Topics listed in `[mqtt] facts` become facts
//! (`mqtt.<topic>`) for rules and triggers. A button press only starts a pipe, the same way
//! a webhook or a schedule does; no message text ever becomes a command.
//!
//! shortcut: plain TCP to a broker on the home network; rumqttc's TLS feature pins
//! rustls-webpki 0.102 (open advisories). Add TLS when a rumqttc release uses 0.103.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use assist_core::config::MqttConfig;
use assist_core::facts::{Facts, Value};
use rumqttc::{AsyncClient, Event, LastWill, MqttOptions, Packet, QoS};
use serde_json::json;
use tokio_util::sync::CancellationToken;

/// How often state is published.
const STATE_EVERY: Duration = Duration::from_secs(30);
/// Wait after a lost connection before trying again.
const RETRY: Duration = Duration::from_secs(5);
/// Longest fact value kept from a message.
const MAX_VALUE: usize = 200;
/// Largest message read.
const MAX_PACKET: usize = 64 * 1024;

/// A paired device, for its online sensor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Its key.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Connected now.
    pub online: bool,
}

/// What the daemon gives the MQTT link.
#[derive(Clone)]
pub struct Hub {
    /// This computer's facts; MQTT facts are set here too.
    pub facts: Facts,
    /// The saved pipes marked `unattended`, which become buttons.
    pub pipes: Vec<String>,
    /// Starts a saved pipe marked `unattended` (as a trigger does).
    pub run_pipe: Arc<dyn Fn(&str) + Send + Sync>,
    /// The paired devices now.
    pub devices: Arc<dyn Fn() -> Vec<Device> + Send + Sync>,
}

/// Topics for node `node`.
struct Topics {
    node: String,
    base: String,
    prefix: String,
}

impl Topics {
    fn new(config: &MqttConfig, node: &str) -> Self {
        Self {
            node: node.to_owned(),
            base: format!("assist/{node}"),
            prefix: config.discovery_prefix.trim_end_matches('/').to_owned(),
        }
    }
    fn status(&self) -> String {
        format!("{}/status", self.base)
    }
    fn state(&self) -> String {
        format!("{}/state", self.base)
    }
    fn run(&self, pipe: &str) -> String {
        format!("{}/run/{pipe}", self.base)
    }
}

/// Runs the link until `stop`: connects, announces, publishes state, handles button
/// presses and fact topics, and reconnects after a lost connection.
pub async fn run(
    config: MqttConfig,
    node: String,
    password: Option<String>,
    hub: Hub,
    stop: CancellationToken,
) {
    let topics = Topics::new(&config, &node);
    let mut options = MqttOptions::new(format!("assist-{node}"), config.host.clone(), config.port);
    options.set_keep_alive(Duration::from_secs(30));
    options.set_max_packet_size(MAX_PACKET, MAX_PACKET);
    options.set_last_will(LastWill::new(
        topics.status(),
        "offline",
        QoS::AtLeastOnce,
        true,
    ));
    if !config.user.is_empty() {
        options.set_credentials(config.user.clone(), password.unwrap_or_default());
    }
    let (client, mut events) = AsyncClient::new(options, 64);
    let (topics, config) = (Arc::new(topics), Arc::new(config));
    let announced = Arc::new(Mutex::new(BTreeSet::new()));
    // The event loop is only ever interrupted by `stop`: a cancelled `poll` can lose an
    // incoming message, and publishing while it waits could fill the request queue.
    tokio::spawn(publish_every(
        client.clone(),
        Arc::clone(&topics),
        hub.clone(),
        Arc::clone(&announced),
        stop.clone(),
    ));
    let mut told = false;
    loop {
        let event = tokio::select! {
            () = stop.cancelled() => {
                let _ = client.try_publish(topics.status(), QoS::AtLeastOnce, true, "offline");
                let _ = client.try_disconnect();
                // Lets the event loop send the last two messages.
                let _ = tokio::time::timeout(Duration::from_secs(2), events.poll()).await;
                return;
            }
            event = events.poll() => event,
        };
        match event {
            Ok(Event::Incoming(Packet::ConnAck(_))) => {
                println!("MQTT is on: {}:{}.", config.host, config.port);
                told = false;
                lock(&announced).clear();
                let (client, config, topics, hub, announced) = (
                    client.clone(),
                    Arc::clone(&config),
                    Arc::clone(&topics),
                    hub.clone(),
                    Arc::clone(&announced),
                );
                tokio::spawn(async move {
                    connected(&client, &config, &topics, &hub).await;
                    announce_devices(&client, &topics, &hub, &announced).await;
                    publish_state(&client, &topics, &hub).await;
                });
            }
            Ok(Event::Incoming(Packet::Publish(message))) => {
                received(&topics, &config, &hub, &message.topic, &message.payload);
            }
            Ok(_) => {}
            Err(err) => {
                if !told {
                    println!("MQTT: {err}; trying again.");
                    told = true;
                }
                tokio::select! {
                    () = stop.cancelled() => return,
                    () = tokio::time::sleep(RETRY) => {}
                }
            }
        }
    }
}

/// Every [`STATE_EVERY`]: new paired devices' sensors, then the state.
async fn publish_every(
    client: AsyncClient,
    topics: Arc<Topics>,
    hub: Hub,
    announced: Arc<Mutex<BTreeSet<String>>>,
    stop: CancellationToken,
) {
    let mut tick = tokio::time::interval(STATE_EVERY);
    tick.tick().await;
    loop {
        tokio::select! {
            () = stop.cancelled() => return,
            _ = tick.tick() => {
                announce_devices(&client, &topics, &hub, &announced).await;
                publish_state(&client, &topics, &hub).await;
            }
        }
    }
}

fn lock(set: &Mutex<BTreeSet<String>>) -> std::sync::MutexGuard<'_, BTreeSet<String>> {
    set.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Just connected: online, the discovery messages for buttons and this computer's sensors,
/// and the subscriptions.
async fn connected(client: &AsyncClient, config: &MqttConfig, topics: &Topics, hub: &Hub) {
    let _ = client
        .publish(topics.status(), QoS::AtLeastOnce, true, "online")
        .await;
    for (topic, payload) in discovery(topics, &hub.pipes) {
        let _ = client.publish(topic, QoS::AtLeastOnce, true, payload).await;
    }
    let _ = client
        .subscribe(format!("{}/run/+", topics.base), QoS::AtLeastOnce)
        .await;
    for topic in &config.facts {
        let _ = client.subscribe(topic.clone(), QoS::AtMostOnce).await;
    }
}

/// The device every entity belongs to, and availability.
fn device(topics: &Topics) -> serde_json::Value {
    json!({
        "identifiers": [format!("assist-{}", topics.node)],
        "name": format!("assist {}", topics.node),
        "manufacturer": "assist",
    })
}

/// Discovery messages: a button per pipe, and this computer's battery and charging sensors.
fn discovery(topics: &Topics, pipes: &[String]) -> Vec<(String, String)> {
    let common = |name: &str, unique: &str| {
        json!({
            "name": name,
            "unique_id": format!("assist_{}_{unique}", topics.node),
            "device": device(topics),
            "availability_topic": topics.status(),
        })
    };
    let mut messages = Vec::new();
    for pipe in pipes {
        let mut config = common(&format!("Run {pipe}"), &format!("run_{pipe}"));
        config["command_topic"] = json!(topics.run(pipe));
        messages.push((
            format!(
                "{}/button/assist_{}/{pipe}/config",
                topics.prefix, topics.node
            ),
            config.to_string(),
        ));
    }
    let mut battery = common("Battery", "battery");
    battery["state_topic"] = json!(topics.state());
    battery["value_template"] = json!("{{ value_json.battery }}");
    battery["unit_of_measurement"] = json!("%");
    battery["device_class"] = json!("battery");
    messages.push((
        format!(
            "{}/sensor/assist_{}/battery/config",
            topics.prefix, topics.node
        ),
        battery.to_string(),
    ));
    let mut charging = common("Charging", "charging");
    charging["state_topic"] = json!(topics.state());
    charging["value_template"] = json!("{{ value_json.charging }}");
    charging["device_class"] = json!("battery_charging");
    messages.push((
        format!(
            "{}/binary_sensor/assist_{}/charging/config",
            topics.prefix, topics.node
        ),
        charging.to_string(),
    ));
    messages
}

/// An online sensor for each paired device not announced yet.
async fn announce_devices(
    client: &AsyncClient,
    topics: &Topics,
    hub: &Hub,
    announced: &Mutex<BTreeSet<String>>,
) {
    for paired in (hub.devices)() {
        if !lock(announced).insert(paired.id.clone()) {
            continue;
        }
        let key = device_key(&paired.id);
        let config = json!({
            "name": format!("{} online", paired.name),
            "unique_id": format!("assist_{}_device_{key}", topics.node),
            "device": device(topics),
            "availability_topic": topics.status(),
            "state_topic": topics.state(),
            "value_template": format!("{{{{ value_json.devices['{key}'] }}}}"),
            "device_class": "connectivity",
        });
        let topic = format!(
            "{}/binary_sensor/assist_{}/device_{key}/config",
            topics.prefix, topics.node
        );
        let _ = client
            .publish(topic, QoS::AtLeastOnce, true, config.to_string())
            .await;
    }
}

/// A short, topic-safe key for a device's id.
fn device_key(id: &str) -> String {
    id.chars()
        .filter(char::is_ascii_alphanumeric)
        .take(16)
        .collect()
}

/// The state every sensor reads: `ON` / `OFF` for binary sensors.
fn state(facts: &Facts, devices: &[Device]) -> serde_json::Value {
    let on = |yes: bool| if yes { "ON" } else { "OFF" };
    let battery = match facts.get("node.battery") {
        Some(Value::Number(n)) => json!(n.round()),
        _ => json!(null),
    };
    let charging = match facts.get("node.charging") {
        Some(Value::Bool(b)) => json!(on(b)),
        _ => json!(null),
    };
    let devices: BTreeMap<String, &str> = devices
        .iter()
        .map(|d| (device_key(&d.id), on(d.online)))
        .collect();
    json!({ "battery": battery, "charging": charging, "devices": devices })
}

async fn publish_state(client: &AsyncClient, topics: &Topics, hub: &Hub) {
    let payload = state(&hub.facts, &(hub.devices)()).to_string();
    let _ = client
        .publish(topics.state(), QoS::AtMostOnce, true, payload)
        .await;
}

/// A message arrived: a button press starts its pipe (the payload is not read); a fact
/// topic's payload becomes the fact `mqtt.<topic>`.
fn received(topics: &Topics, config: &MqttConfig, hub: &Hub, topic: &str, payload: &[u8]) {
    if let Some(pipe) = topic.strip_prefix(&format!("{}/run/", topics.base)) {
        if hub.pipes.iter().any(|p| p == pipe) {
            (hub.run_pipe)(pipe);
        }
        return;
    }
    if config.facts.iter().any(|filter| matches(filter, topic)) {
        hub.facts.set(&fact_name(topic), fact_value(payload));
    }
}

/// Whether `topic` matches subscription `filter` (`+` one level, `#` the rest).
fn matches(filter: &str, topic: &str) -> bool {
    let mut levels = topic.split('/');
    for part in filter.split('/') {
        match (part, levels.next()) {
            ("#", _) => return true,
            ("+", Some(_)) => {}
            (part, Some(level)) if part == level => {}
            _ => return false,
        }
    }
    levels.next().is_none()
}

/// `home/kitchen/temp` -> `mqtt.home.kitchen.temp`.
fn fact_name(topic: &str) -> String {
    let name: String = topic
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '.'
            }
        })
        .collect();
    format!("mqtt.{}", name.trim_matches('.'))
}

/// A number, `true`/`false` (also `on`/`off`), or bounded text.
fn fact_value(payload: &[u8]) -> Value {
    let text = String::from_utf8_lossy(payload);
    let text = text.trim();
    if let Ok(n) = text.parse::<f64>() {
        if n.is_finite() {
            return Value::Number(n);
        }
    }
    match text.to_ascii_lowercase().as_str() {
        "true" | "on" => Value::Bool(true),
        "false" | "off" => Value::Bool(false),
        _ => Value::Text(text.chars().take(MAX_VALUE).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> MqttConfig {
        MqttConfig {
            facts: vec!["home/+/temp".to_owned(), "door/#".to_owned()],
            ..MqttConfig::default()
        }
    }

    #[test]
    fn discovery_offers_buttons_and_sensors() {
        let topics = Topics::new(&config(), "laptop");
        let messages = discovery(&topics, &["backup".to_owned()]);
        let (topic, payload) = &messages[0];
        assert_eq!(topic, "homeassistant/button/assist_laptop/backup/config");
        let payload: serde_json::Value = serde_json::from_str(payload).unwrap();
        assert_eq!(payload["command_topic"], "assist/laptop/run/backup");
        assert_eq!(payload["availability_topic"], "assist/laptop/status");
        assert_eq!(messages.len(), 3, "a button, battery and charging");
    }

    #[test]
    fn messages_become_facts_and_presses_run_only_listed_pipes() {
        let config = config();
        let topics = Topics::new(&config, "laptop");
        let ran = Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = Arc::clone(&ran);
        let hub = Hub {
            facts: Facts::default(),
            pipes: vec!["backup".to_owned()],
            run_pipe: Arc::new(move |pipe: &str| log.lock().unwrap().push(pipe.to_owned())),
            devices: Arc::new(Vec::new),
        };
        received(
            &topics,
            &config,
            &hub,
            "assist/laptop/run/backup",
            b"anything",
        );
        received(&topics, &config, &hub, "assist/laptop/run/other", b"");
        assert_eq!(*ran.lock().unwrap(), ["backup"]);
        received(&topics, &config, &hub, "home/kitchen/temp", b" 21.5 ");
        received(&topics, &config, &hub, "door/front/open", b"ON");
        received(&topics, &config, &hub, "garage/temp", b"9");
        assert_eq!(
            hub.facts.get("mqtt.home.kitchen.temp"),
            Some(Value::Number(21.5))
        );
        assert_eq!(
            hub.facts.get("mqtt.door.front.open"),
            Some(Value::Bool(true))
        );
        assert_eq!(hub.facts.get("mqtt.garage.temp"), None);
    }

    #[test]
    fn topic_filters_and_state() {
        assert!(matches("a/+/c", "a/b/c"));
        assert!(!matches("a/+/c", "a/b/c/d"));
        assert!(matches("a/#", "a/b/c"));
        assert!(!matches("a/b", "a"));
        let facts = Facts::default();
        facts.set("node.battery", Value::Number(81.4));
        let devices = [Device {
            id: "abc-123".to_owned(),
            name: "Phone".to_owned(),
            online: true,
        }];
        let state = state(&facts, &devices);
        assert_eq!(state["battery"], 81.0);
        assert_eq!(state["devices"]["abc123"], "ON");
        assert!(state["charging"].is_null());
    }
}
