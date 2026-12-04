# Phone and devices

The Android app, and the computer and phone working together. The index of all documentation is [README.md](README.md).

## Contents

- [Android app](#android-app)
- [Devices: computer and phone together](#devices-computer-and-phone-together)

## Android app

The Assist app runs the same core as the computer, on the phone, offline. It handles calls,
texts, volume, locking, apps, screenshots, screen text and recording, by typing or voice, and
can link to the computer.

Requirements: Android 8.0 (API 26) or later; screenshots need Android 11. Built and tested on
arm64 phones; an x86_64 build is included for the emulator.

### Build

You need, besides Rust and [just](https://github.com/casey/just):

| Tool | Version | Notes |
| --- | --- | --- |
| Android SDK | compileSdk 36 | Android Studio installs it |
| Android NDK | 28.2.13676358 | Set `ANDROID_NDK_HOME` to it |
| JDK | 17+ | Android Studio's bundled JBR works |
| [cargo-ndk](https://github.com/bbqsrc/cargo-ndk) | latest | `cargo install cargo-ndk` |
| Rust targets | | `rustup target add aarch64-linux-android x86_64-linux-android` |

Then:

```sh
just android
```

This builds the core for arm64 and x86_64 (fetching the sherpa-onnx Android libraries once,
checked against a pinned SHA-256), generates the Kotlin bindings and runs Gradle. The APK is
`android/app/build/outputs/apk/debug/app-debug.apk`.

On Windows (PowerShell), point the build at the tools first, for example:

```powershell
$env:ANDROID_NDK_HOME = "C:\Android\ndk\28.2.13676358"
$env:JAVA_HOME = "C:\Program Files\Android\Android Studio\jbr"
just android
```

#### Release build

A release APK is signed with your own key. Make the key once (keytool asks for a password),
and keep a backup of the file and its password: updates must be signed with the same key.

```powershell
& "C:\Program Files\Android\Android Studio\jbr\bin\keytool.exe" -genkeypair -keystore "$HOME\assist-release.jks" -alias assist -keyalg RSA -keysize 4096 -validity 10000
```

Then build it (apksigner asks for the password); pass another keystore path as an argument:

```sh
just android-release
```

The APK is `android/app/build/outputs/apk/release/assist-release.apk`. It needs `ANDROID_HOME`
with build-tools 36.1.0, besides the tools above.

Android refuses to update an app signed with another key, so going from the debug build to
the release build (or back) means `adb uninstall com.wyserian.assist` first, which deletes the
app's data (pairing, models, notes); pair again afterwards.

### Install

With USB debugging on and the phone connected:

```sh
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
adb install -r android/app/build/outputs/apk/release/assist-release.apk   # the release build
```

`-r` keeps the app's data (pairing, models, notes) when updating. The app's id is
`com.wyserian.assist`; earlier builds were `dev.assist.app`, a different app to Android, so
uninstall that one (`adb uninstall dev.assist.app`) and pair again.

### First start

1. Open **Assist**.
2. Allow **contacts**, so "call mom" and "text dad" find people by name.
3. Type a request in **Say something** and tap the send button, or tap the mic and say it.

Other permissions are asked the first time a request needs them: phone (calls), SMS,
microphone, notifications, camera (only while scanning a pairing code) and screen capture
(each time you record the screen).

### Using it

| Control | What |
| --- | --- |
| **Say something** + send button | A typed request. The button beside the field is the send arrow while there is text |
| Mic button | Push-to-talk: one spoken request. It is the mic while the field is empty, and a stop square while listening, which ends it early |
| **Listen for the wake word** | Hands-free: listens for "hey Bee" in the background, with a notification while it does |
| **Yes** / **No** | Appear when a request heard by the wake word needs a confirmation |
| **Link to computer** | Pair with the computer (see below) |
| **Send to <computer>** | When on, every request (typed, push-to-talk or after the wake word) goes to the computer instead of this phone |

Assist can also be the phone's digital assistant app: choose it in Android settings under
Default apps, Digital assistant app. A long press on Home (or the assistant gesture) then
opens it listening.

#### What it does on the phone

| Say | Notes |
| --- | --- |
| `call mom`, `text dad saying on my way` | Asks first, then calls or sends the SMS |
| `whatsapp mom saying on my way` | Asks first, then opens WhatsApp on Mom's chat with the text typed in; you tap Send. The number needs its country code |
| `open camera`, `open whatsapp` | Any launcher app, by its label |
| `set volume to 40` | Media volume, in percent |
| `lock the phone` | Needs the Assist accessibility service |
| `take a screenshot` | Saved to the gallery in `Pictures/Assist`; needs the accessibility service and Android 11 |
| `read the screen` | Reads the text on the screen (screen only, not image files) |
| `record screen for 30s`, `record audio for 2 min` | Asks Android for screen capture each time; saved to `Movies/Assist` or `Music/Assist` |
| `stop recording` | Ends the recording and saves it, like Stop in its notification |
| `remember ...`, `where is ...`, `forget ...` | Notes stay on the phone |
| Pipes, e.g. `read the screen \| filter total` | The text transforms work on the phone too |

Full list: [Commands](guide.md#commands).

#### The accessibility service

`lock` and `screenshot` use the **Assist** accessibility service. The first time, the app
opens Accessibility settings: turn on Assist there, then ask again. The service subscribes to
no events and reads no window content; it only locks and takes screenshots when you ask.

#### Voice

Voice works offline. The first time you use push-to-talk, the wake word or screen reading,
the app shows the models it needs with their size and asks before downloading them. Spoken
replies use the phone's text-to-speech voice.

- Push-to-talk requests count as typed (you are holding the phone); the reply is spoken.
- Wake-word requests get `voice` trust: calls and texts then need **Yes** on screen.

#### Notifications

Assist can read notifications from messaging apps you list, say "what did I miss", react to
them with rules, and pass them to the computer.

1. List the apps in the phone's config (see [below](#the-phones-config)):
   ```toml
   [notifications]
   apps = ["com.whatsapp", "org.telegram.messenger"]
   ```
   The package name is in the app's Play Store address (`id=...`).
2. Reopen Assist. It opens Android's **Notification access** settings once: turn on
   Assist. A sideloaded app may first need **Allow restricted settings** in Assist's app
   info.
3. Say or type `read my notifications`.

Only the listed apps count; everything else (codes, bank messages) never reaches assist.
Ongoing notifications (music, a call) and repeats are skipped. The newest 50 are kept in
memory only. With `mirror = true` (the default) each one also goes to the paired computer
while connected, where it shows in the dashboard and `assist listen` says it (not during
quiet hours). A rule such as `on = "notification.title == 'Priye'"` tells you when someone
writes (see [Pipes and automation](guide.md#proactive-messages-1)).

#### Proactive messages on the phone

The phone has its own facts: `node.battery`, `node.charging` and `screen.locked`. Rules in
its config (see below) can use them, such as a low battery warning. Messages are spoken, or
shown as notifications.

### The phone's config

The app reads an optional `config.toml` (same format as the computer's, at most 64 KB) from
its private files. With a debug build you can put one there:

```sh
adb push config.toml /data/local/tmp/assist-config.toml
adb shell run-as com.wyserian.assist cp /data/local/tmp/assist-config.toml files/config.toml
adb shell rm /data/local/tmp/assist-config.toml
```

Then close and reopen the app. Useful sections: `[persona]`, `[voice]`, `[contacts]`,
`[commands.<name>]`, `[replies]`, `[proactive]`, `[notifications]`. See [Configuration](reference.md#configuration).

### Linking to the computer

1. On the computer: `assist serve`, then in another terminal `assist node pair`.
2. In the app: **Link to computer**, then **Scan** the code (or paste its text, which starts
   with `assist-pair:`) and tap **Link**.
3. The app says "Linked to <computer>". **Send to <computer>** is switched on.

While the app runs it keeps a connection to the computer, so "call mom" said to the computer
runs on the phone. Each such request shows in the chat as "The computer asked: ...".

To let the computer reach the phone while Assist is closed, install the **ntfy** app (from
F-Droid or Google Play). Assist registers with it after linking; if it is missing the app says
"Install the ntfy app so the computer can reach this phone while Assist is closed."

Details and limits: [Devices](#devices-computer-and-phone-together).

### Troubleshooting

| Problem | Try |
| --- | --- |
| "Allow contacts so I can call and text people by name." | Allow contacts in the app's Android settings |
| A contact is not found | Check the name in the address book; `assist run --explain call <name>` on the computer shows the match |
| "Turn on Assist in Accessibility settings, then ask again." | Settings, Accessibility, Assist, on |
| It did not hear me | Check the microphone permission; speak once the button shows **Stop** |
| "The computer is not reachable; is assist serve running?" | Start `assist serve`; check that both devices are online |
| "Not linked: the pairing code is wrong or expired; make a new one" | Codes work once, for 5 minutes: run `assist node pair` again |

## Devices: computer and phone together

Pair the phone with the computer once. After that the computer can run phone commands on
the phone ("call mom" said to the computer), and the phone can send its requests to the
computer.

### How devices connect

- Devices talk over [iroh](https://iroh.computer): direct QUIC connections, encrypted end to
  end, across Wi-Fi and mobile data, without a VPN or port forwarding. When no direct path
  exists, traffic goes through n0's free public relays, which see only encrypted data.
- Each device has its own key (`node.key` in its data directory). The key is its identity:
  the computer accepts only keys it paired, and the phone only talks to the computer key it
  paired with.
- The computer is the **hub**: it keeps the list of paired devices (`peers.json`); the phone
  keeps its hub (`hub.json`).
- Nothing here opens a port on your network. The daemon's own WebSocket stays on loopback.

### Pairing

1. On the computer, with `assist serve` running:
   ```sh
   assist node pair
   ```
   It shows a QR code and the same code as text:
   ```text
   In the Assist app: Link to computer, then scan this code or paste:
   assist-pair:<computer key>:<secret>
   ```
2. On the phone: **Link to computer**, **Scan** (or paste the text), **Link**.
3. The computer prints `Paired <phone name>.`; the phone shows `Linked to <computer>.`.

The code holds the computer's key and a one-time secret. It works once, for 5 minutes; a new
`assist node pair` replaces the old code. Pairing again from the same phone just renames it. Up
to 32 devices can be paired.

Only a token client (the CLI on the computer) can make pairing codes, so a paired phone
cannot pair more devices.

### Phone commands from the computer

The computer offers the phone's commands it cannot do itself: `call`, `send_sms`,
`set_volume`, `lock` (and others the phone announces). When the phone connects it also sends
its contact **names** (not numbers), so the computer understands "text mom".

```text
$ assist run text mom saying running late
Text Mom: running late?
> yes
On CPH2569.
```

1. You confirm on the computer. The request is checked against the computer's policy with
   your trust level there.
2. The computer sends the confirmed plan to a connected phone that announced the command.
3. The phone runs it without asking again (you already confirmed), shows "The computer
   asked: Text Mom: running late" in its chat, and reports the result.
4. The job on the computer shows "On <phone>." and the phone's output.

The phone runs only its own phone commands for the computer; anything else is refused.

Use `assist run`, `assist listen` or the dashboard for this: `assist shell` runs without the
daemon and cannot reach the phone.

### When the phone is away

If no phone that can run the command is connected, the request waits up to **10 minutes**:

- With push set up (below), the job says `Waking <phone>.` and the computer wakes the phone.
- Without it, the job says `Waiting for <phone>; open Assist on it.`
- As soon as the phone connects, the request goes to it.
- After 10 minutes the job fails with `<phone> did not connect within 10 minutes; open Assist
  on it`.

While the Assist app is open it reconnects every 15 seconds, so opening the app is enough.

### Push wake-ups

To reach the phone while Assist is closed, the phone uses
[UnifiedPush](https://unifiedpush.org) with the **ntfy** app as its distributor and ntfy.sh's
public server.

1. Install **ntfy** on the phone (F-Droid or Google Play). No account is needed.
2. Open Assist once after linking. It registers with ntfy and sends its push address to the
   computer on the next connection; the computer keeps it in `peers.json`.
3. When a request waits for the phone, the computer posts an empty message to that address
   (at most once a minute, with the system `curl`, HTTPS only).
4. ntfy wakes Assist, which connects to the computer and gets the request over the secure
   link. It stays up for about 2.5 minutes with a "Running a request from the computer."
   notification.

What the push carries: nothing. It only makes the phone connect; the request itself comes
over the authenticated iroh connection. Someone who learned the push address could make the
phone connect to your computer, and nothing more.

Limits:

- Texts work with the app closed. Calls may not: Android can block an app in the background
  from opening the dialer.
- Battery savers can delay pushes. If wake-ups are slow, let ntfy (and Assist) run
  unrestricted in the phone's battery settings.

### Notifications on the computer

With `[notifications] apps` set on the phone (see [Android app](#notifications)),
each new notification from those apps also goes to the computer while the phone is
connected. The dashboard's chat shows it, `assist listen` says it (not during quiet hours),
`read my notifications` on the computer lists them, and the computer's proactive rules can
react to them. Set `mirror = false` in the phone's `[notifications]` to keep them on the
phone.

### Talking to the computer from the phone

With **Send to <computer>** on, everything you type or say (with the mic button or after the
wake word) goes to the computer's assistant as its owner, with `owner_remote` trust: for example `run backup` or
`open firefox` on the computer. Replies and job output show in the phone's chat. Switch it
off to talk to the phone itself. Phone-only commands said this way ("call mom") come back
to the phone, as they do when typed on the computer.

### Seeing your devices

```sh
assist node
```

```text
CPH2569              connected, can be woken
    does: open_app, call, send_sms, send_whatsapp, set_volume, lock, screenshot, ocr, record
    key:  9f2c...
```

The dashboard's **Nodes** tab shows the same: each device's state (connected, away, or away
but can be woken), requests running on it or waiting for it, what it can do, when it was
paired and when it was last seen.

### Removing a device

```sh
assist node remove CPH2569      # by name or key; asks first
```

Or **Remove** in the Nodes tab. The device is unpaired at once and its connection dropped;
requests waiting for it fail. To use it again it must pair again with `assist node pair`. On the
phone, clear the app's storage (or reinstall it) to forget the computer as well.
