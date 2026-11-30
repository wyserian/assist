# Telegram

assist works with Telegram in two separate ways:

- [**The bot**](#the-bot): you talk to assist from Telegram, anywhere.
- [**Your own account**](#your-own-account): assist sends and reads messages as you
  ("telegram priye saying hi", "read my telegram messages").

## The bot

Talk to assist on your computer from Telegram, from anywhere: "run backup", "text mom saying
on my way" (sent by the paired phone), "what's the wifi password". Replies, questions and
job output come back in the chat.

The computer only reaches out to Telegram (it polls the Bot API); nothing on your network is
opened.

### Set it up

1. **Make a bot.** In Telegram, open **@BotFather**, send `/newbot` and follow it. It gives
   you a token like `123456789:AAF...`. Keep it private.
2. **Store the token** on the computer as a secret (it is never shown again, and never
   logged):
   ```sh
   assist secret set telegram_bot_token
   ```
3. **Turn the bot on** in `config.toml`:
   ```toml
   [sources.telegram]
   enabled = true
   allowed_user_ids = []
   ```
4. **Find your user id.** Restart `assist serve`, then send your bot any message. The
   daemon prints:
   ```text
   Telegram: ignored a message from user 123456789; add the id to [sources.telegram]
   allowed_user_ids to let them in.
   ```
   Put that number in the list and restart again:
   ```toml
   allowed_user_ids = [123456789]
   ```
5. Send `/start`, then any request.

### Using it

- Write what you would type on the computer: `open firefox`, `run backup`, `search rust
  tokio`, `call mom`.
- Questions come with **Yes** and **No** buttons; typing `yes` or `no` works too.
- Job output arrives as messages, gathered a little so a busy job does not flood the chat.
  Very long output is cut.
- Phone commands ("text mom ...") run on the paired phone, which is woken if needed (see
  [devices.md](devices.md)).
- Each request appears in the dashboard (Jobs, Waiting, Audit, Clients) with the source
  `telegram:<your id>`.

### What the bot may do

Messages from allowed users get `owner_remote` trust, like a paired phone, with one change:

- **Shell commands and scripts are refused** (`$ ...`, `run backup`), so a stolen Telegram
  account cannot run commands on your computer. To allow them (they still ask first):
  ```toml
  [sources.telegram]
  shell = true
  ```
- Calls, texts, file writes, recording and "remember" ask first.
- Settings, secrets and admin actions are not reachable from Telegram.
- Messages from anyone not in `allowed_user_ids`, and anything in groups, are ignored.

Change any of this with `[policy]` (see [security.md](security.md#the-policy-table)).

### Reference

```toml
[sources.telegram]
enabled = false          # run the bot
allowed_user_ids = []    # Telegram user ids allowed to use it
shell = false            # allow shell commands and scripts from Telegram (asked first)
```

| Secret | What |
| --- | --- |
| `telegram_bot_token` | The token from BotFather |

### Troubleshooting

| The daemon says | Do |
| --- | --- |
| `Telegram is off for now: set the bot token with: assist secret set telegram_bot_token` | Store the token; the daemon picks it up within 30 seconds |
| `Telegram refused the bot token (Unauthorized)` | The token is wrong or was revoked in BotFather; set it again |
| `Telegram is on but [sources.telegram] allowed_user_ids is empty` | Add your user id (step 4) |
| Nothing, and the bot does not answer | Check `enabled = true`, restart `assist serve`, and check the computer is online |

To stop using it, set `enabled = false` (or delete the secret) and restart the daemon. In
BotFather, `/revoke` makes the old token useless.

## Your own account

assist can log into your personal Telegram account on the computer and then:

| Say | What |
| --- | --- |
| `telegram priye saying on my way` | Asks first ("Telegram Priye: on my way?"), then sends from your account |
| `message dad on telegram that I'm late` | The same |
| `read my telegram messages` | Reads unread private chats (up to 10 chats, 3 messages each), without marking them read |
| (a new private message) | Goes to the notification inbox: shown in the dashboard, spoken by `assist listen` outside quiet hours, listed by `read my notifications`, and usable in rules (`notification.app == 'Telegram'`) |

The names of your private chats join the contacts list, so "telegram priye" matches the
chat named Priye.

### Log in

1. At [my.telegram.org](https://my.telegram.org), sign in, open **API development tools**
   and create an app (any name). Note its **api_id** (a number) and **api_hash** (32
   characters).
2. With `assist serve` running:
   ```sh
   assist telegram login
   ```
   Type the API id, the API hash and your phone number with its country code. Telegram
   sends a code to your Telegram app; type it. If your account has a password (two-step
   verification), type that too; it is shown while you type.
3. The daemon connects within half a minute and prints `Telegram account is on.`

```sh
assist telegram status     # logged in as ...
assist telegram logout     # signs out and deletes the saved login
```

### What to know

- The saved login (`telegram.session` in the data directory, readable by your user only)
  is full access to your account, like a logged-in Telegram app. `assist telegram logout`
  ends it; so does ending the session in Telegram's **Settings, Devices**.
- The API id and hash are stored as the secrets `telegram_api_id` and `telegram_api_hash`.
  The code and password are passed to Telegram and never stored.
- Only the CLI on this computer can log in or out. Sending asks first, from every source.
- Messages from other people are data: read out and shown, never run as commands.
- This uses [grammers](https://codeberg.org/Lonami/grammers), a Telegram client library, not
  Telegram's official app. Telegram allows third-party clients, but an account that sends
  spam-like traffic can be limited.
- It runs on the computer. On the phone, use the Telegram app.

