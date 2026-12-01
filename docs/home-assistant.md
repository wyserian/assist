# MQTT and Home Assistant

assist can join your MQTT broker, the one [Home Assistant](https://www.home-assistant.io)
uses (for example its Mosquitto add-on). Home Assistant then finds assist by itself:

- **Buttons:** each saved pipe marked `unattended` becomes a button "Run <pipe>". Pressing it
  starts the pipe, the same way a schedule or a webhook does.
- **Sensors:** this computer's battery and charging state, and an online sensor for each
  paired device.
- **Availability:** assist shows as unavailable in Home Assistant while the daemon is off.

And topics you choose become facts in assist, for rules and triggers ("tell me when the
garage door opens", "run the backup when the house is empty").

## Set it up

1. Have an MQTT broker with discovery on in Home Assistant (the default for the MQTT
   integration). Make a user for assist on the broker.
2. In `config.toml`:
   ```toml
   [mqtt]
   enabled = true
   host = "192.168.1.10"        # the broker
   user = "assist"
   password = "mqtt"            # the secret that holds the password
   facts = ["home/+/temperature", "garage/door"]

   [pipes]
   backup = { run = "run backup", unattended = true }
   ```
3. Store the password and restart the daemon:
   ```sh
   assist secret set mqtt
   assist serve
   ```
   It prints `MQTT is on: 192.168.1.10:1883.` The device "assist <computer>" appears in
   Home Assistant under the MQTT integration.

## Facts from topics

Every message on a topic in `facts` (`+` matches one level, `#` the rest) sets the fact
`mqtt.<topic>`, with `/` turned into `.`:

| Topic and message | Fact |
| --- | --- |
| `home/kitchen/temperature` = `21.5` | `mqtt.home.kitchen.temperature = 21.5` |
| `garage/door` = `on` | `mqtt.garage.door = true` |
| `alarm/state` = `armed_away` | `mqtt.alarm.state = 'armed_away'` |

Use them like any fact:

```toml
[[proactive.rules]]
name = "garage open"
on = "mqtt.garage.door"
say = "The garage door is open."

[[triggers]]
run = "backup"
on = "mqtt.alarm.state == 'armed_away'"
```

`assist facts` lists the current values.

## Topics

| Topic | What |
| --- | --- |
| `assist/<node>/status` | `online` / `offline` (retained; `offline` is the last will) |
| `assist/<node>/state` | JSON with `battery`, `charging` and `devices` (every 30 seconds) |
| `assist/<node>/run/<pipe>` | A message here runs the pipe; its text is not read |
| `homeassistant/...` | The discovery messages |

`<node>` is `[mqtt] node`, or this computer's name.

## Safety

- A button press can only start a saved pipe you marked `unattended`, and only if it runs
  without a confirmation, exactly like a schedule. What a message says is never run.
- Anyone who can publish on your broker can press the buttons: give assist its own broker
  user, and limit who may write to `assist/#` with the broker's access rules.
- Facts from topics are values for conditions; they never become commands.
- The connection is plain MQTT (no TLS), meant for a broker on your home network. TLS is not
  offered yet, because the MQTT library's TLS support depends on a certificate checker with
  open security advisories.

## Reference

```toml
[mqtt]
enabled = false
host = ""                          # the broker's host name or address
port = 1883
user = ""                          # optional
password = ""                      # the secret with the password
node = ""                          # a-z, 0-9, - and _; empty for the computer's name
discovery_prefix = "homeassistant"
facts = []                         # topics whose messages become facts (at most 64)
```
