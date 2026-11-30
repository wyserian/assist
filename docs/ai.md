# AI (optional)

assist works without any AI: commands come from phrases. You can add an AI model for what
no phrase matches. It then chats back, proposes a command, or suggests something to
remember. It is off by default.

What the model can and cannot do:

- It only **proposes**. A proposed command is read back and runs only when you say yes, even
  a command that would not ask when typed.
- It may propose only commands from a menu: never shell commands or scripts, and nothing the
  policy denies to an untrusted source (recording, settings, secrets, ...).
- It never sees secrets. With `memory = true` it gets the few memory records that match the
  request (at most 5), nothing else.
- Its words are data: they are shown and spoken, never run.

## Set it up

assist talks to any **OpenAI-compatible** chat API: a local model with Ollama, or a cloud
service.

### Local, with Ollama (private, free)

1. Install [Ollama](https://ollama.com) and pull a small model:
   ```sh
   ollama pull llama3.2:3b
   ```
2. In `config.toml`:
   ```toml
   [ai]
   enabled = true
   url = "http://localhost:11434/v1"
   model = "llama3.2:3b"
   ```
3. Restart `assist serve`. It prints `AI is on: llama3.2:3b at localhost:11434.`

A 3B model on a laptop without a GPU takes several seconds per answer.

### Cloud (fast; requests leave the computer)

```toml
[ai]
enabled = true
url = "https://api.example.com/v1"   # the service's OpenAI-compatible base URL
model = "model-name"
key = "ai"                           # the secret that holds the API key
```

```sh
assist secret set ai
```

Every request to a cloud model is written to the audit log (host and number of memory
records, not the text).

## Using it

Say or type something no phrase matches:

```text
> how are you today
Doing well, Prime. What can I do?
> it's too loud in here
Turning it down.
set_volume: level = 30?
> yes
Volume 30.
> I always take the 8:15 train
Noted.
remember: text = I always take the 8:15 train?
> yes
Okay, I'll remember that.
```

- The model keeps the last 10 lines of each conversation as context.
- If it does not answer (service down, timeout), you get the usual "Sorry, please say that
  again."
- It works in the dashboard chat, `assist run`, `assist listen`, the Telegram bot and from a
  paired phone. It does not run in `assist shell`, which has no daemon.

## Autopilot planning

An autopilot goal can let the model plan its steps instead of running a saved pipe:

```toml
[[autopilot.goals]]
name = "quiet-nights"
objective = "At night, turn the volume down"
plan = true
trigger = { at = "23:00" }
allow = ["set_volume"]
expires = "2026-12-31"
```

Each time it fires, the model proposes up to 5 steps from the goal's `allow` list. A step
outside the list, or one that would need a confirmation, pauses the goal and tells you why.
See [automation.md](automation.md#autopilot).

## Persona rephrasing

```toml
[ai]
rephrase = true
```

Rewords plain replies ("Volume 30.") in the persona's voice. A reworded line is used only if
it keeps every number and quoted text; questions are never reworded, so what you confirm is
exactly what runs. Each reworded reply costs one model call.

## Reference

```toml
[ai]
enabled = false                       # use the model
url = "http://localhost:11434/v1"     # OpenAI-compatible base URL; https, or http on this machine
model = "llama3.2:3b"
key = ""                              # secret with the API key; empty for none
timeout = "60s"                       # longest wait for one answer
rephrase = false                      # reword plain replies in the persona's voice
memory = true                         # send matching memory records (at most 5)
```

Changes apply after restarting `assist serve`.
