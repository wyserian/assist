# Plugins (MCP)

assist can use tools from [MCP](https://modelcontextprotocol.io) servers: small programs
that offer tools over the Model Context Protocol, such as GitHub, a calendar or a database.
Each tool becomes an assist command.

## Add a plugin

1. Install the MCP server program (follow its own instructions).
2. Get the sha256 of the program file, which pins exactly that version:
   ```powershell
   (Get-FileHash -Algorithm SHA256 "C:\path\to\github-mcp-server.exe").Hash
   ```
   ```sh
   sha256sum /usr/local/bin/github-mcp-server
   ```
3. Add it to `config.toml`:
   ```toml
   [plugins.github]
   command = ["github-mcp-server", "stdio"]
   sha256 = "<the hash>"
   version = "1.2.0"                    # for your notes
   capabilities = ["read", "send"]      # what its tools may do
   secrets = { GITHUB_TOKEN = "github" }
   tools = ["search_issues", "create_issue"]   # optional; empty for all
   ```
4. Store any secret it needs and restart the daemon:
   ```sh
   assist secret set github
   assist serve
   ```
   The daemon prints `Plugin github: 2 tool(s).`, or why it is off.

## Using its tools

Each tool is a command named `<plugin>_<tool>`, for example `github_search_issues`.

- **Typed**, with its arguments as JSON, or as plain text when the tool has one parameter:
  ```text
  > github_search_issues {"query": "crash on start", "repo": "me/app"}
  > github_search_issues crash on start
  ```
- **With the AI model on** ([ai.md](ai.md)), tools are on the model's menu with their
  descriptions, so "find issues about the crash on start" can become a proposal, which is
  read back and runs only on your yes.

The output is shown as lines; it is treated as untrusted data.

## Safety

- **Pinned.** The program's sha256 is checked before every start; a changed file is not
  started, and the daemon prints the new hash so you can check it and update the config.
  Pin the program that actually runs: for a server started through an interpreter (`node`,
  `python`, `npx`), pin the interpreter and keep the script in a folder only you can write.
- **Granted, not claimed.** Its tools get exactly the `capabilities` you list (at least
  one), whatever the server says about itself. The policy table then decides what asks first
  for each source ([security.md](security.md#the-policy-table)); `["read"]` runs when you
  type it, `["send"]` always asks.
- **Secrets only when granted.** The program starts with a clean environment (only `PATH`,
  the temp and home folders and similar) plus the secrets you map in `secrets`.
- **Separate process.** A crashing plugin takes down only its own tools; the daemon keeps
  running. Restart the daemon to start it again.
- **Bounded.** At most 64 tools per plugin and 1000 output lines per call; a plugin must
  start and list its tools within 20 seconds.

## Reference

```toml
[plugins.<name>]                  # name: a-z and 0-9
command = ["program", "arg"]      # the program (a path, or found on PATH) and its arguments
sha256 = "..."                    # hex sha256 of the program file
version = ""                      # optional, for your notes
capabilities = ["read"]           # read, apps, media, shell, fs.write, delete, rename.bulk,
                                  # send, net.scan, record, memory.write, ...
secrets = { ENV_VAR = "secret" }  # optional: environment variable -> secret name
tools = []                        # optional: the tools to offer; empty for all
```
