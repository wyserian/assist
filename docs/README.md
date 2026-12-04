# assist documentation

The user and developer guide for assist 0.12.0 and the unreleased changes on `main`. The project overview is in the
[README](../README.md); the design and its reasons are in [PLAN.md](../PLAN.md).

The documentation is five files, one per topic, plus a one-page map of everything. Each
starts with its own contents list.

| File | Covers |
| --- | --- |
| [The map](mindmap.md) | How assist works on one page: the request flow and every command, phrase and feature, linked to the details. Interactive and searchable: [mindmap.html](mindmap.html), opened in a browser |
| [Using assist](guide.md) | Installing, the CLI, everything you can say, pipes and automation, voice, the dashboard |
| [Phone and devices](phone.md) | The Android app, pairing it with the computer, phone commands from the computer |
| [Integrations](integrations.md) | The optional AI model, MCP plugins, Telegram, MQTT and Home Assistant |
| [Configuration and security](reference.md) | Every `config.toml` key, phrases and replies, trust levels and the audit log |
| [Development](development.md) | Building, testing and changing the code; rules every change follows |

## Find a topic

| Read | To |
| --- | --- |
| [The map](mindmap.md) | See how it all fits together before reading the details |
| [Install](guide.md#install) | Install assist on the computer, start it at login, find its files, update it |
| [CLI reference](guide.md#cli-reference) | Look up any `assist` command, its options and the interactive shell |
| [Commands](guide.md#commands) | See everything you can say or type, with examples and what asks first |
| [Pipes and automation](guide.md#pipes-and-automation) | Chain commands, save pipes, schedule them, react to facts, set up proactive rules and autopilot |
| [Voice](guide.md#voice) | Talk to the computer, set the wake word, record your voiceprint |
| [Dashboard](guide.md#dashboard) | Use the web control panel |
| [Android app](phone.md#android-app) | Build, install and use the phone app |
| [Devices](phone.md#devices-computer-and-phone-together) | Pair the phone, run phone commands from the computer, wake the phone by push |
| [AI](integrations.md#ai-optional) | Add an optional AI model for chat and proposals |
| [Plugins](integrations.md#plugins-mcp) | Add MCP servers whose tools become commands |
| [Telegram](integrations.md#telegram) | Talk to assist from Telegram, and send and read as yourself |
| [Home Assistant](integrations.md#mqtt-and-home-assistant) | Join your MQTT broker: buttons, sensors, topics as facts |
| [Configuration](reference.md#configuration) | Every `config.toml` section and key, with defaults |
| [Phrases and replies](reference.md#phrases-and-replies) | Teach new phrases, override built-in ones, reword replies |
| [Security](reference.md#security) | Understand trust levels, confirmations, the policy table, secrets and the audit log |

## Words used in these pages

- **Command:** something assist can do, such as `open_app` or `send_sms`. A **phrase** is a
  way of saying it ("open firefox").
- **Slot:** a part of a command that changes, such as the app in "open firefox".
- **Job:** one running command. Jobs have ids (`#12`), a state, a log and a lane.
- **Pipe:** commands joined with `|`, each stage reading the lines of the one before.
- **Fact:** a piece of device state, such as `node.battery`, used in conditions.
- **Daemon:** `assist serve`, the background program the CLI, dashboard and phone talk to.
- **Hub:** the computer that paired devices connect to.
- **Trust level:** how much assist trusts where a request came from: `local`,
  `owner_remote`, `voice`, `untrusted` or `autopilot`.
