# Tizzone

**A terminal agent for one local model: Mistral 5 Nano.** Written in Rust, about 3,200 lines, three dependencies. It has no telemetry and talks only to your own server, unless you turn on the network or connect other programs.

*[Leggilo in italiano](README.it.md)*

![Tizzone fixing a bug: it ran the tests, found the cause and asks before editing](docs/edit.png)

Agents built for cloud models send long instructions, dozens of tools, and trust the model to know when it is done. On a local model every extra token costs time, reasoning sometimes never stops, and "done" is often not true. Tizzone does the opposite: **the model gets one small, clean job at a time, and the program keeps memory, checks and the decision on what is finished.**

## What it does

- **Checks the work itself.** When the model says it is done, Tizzone opens changed pages in a hidden browser (errors, blank page, nothing moves, no reaction to controls, phone width), runs syntax checks and your tests. If it cannot check something it says *not verified*, never *done*.
- **Climbs a ladder only when needed.** Direct → fix with the exact error → restart from scratch with notes on what failed → an independent reviewer with read-only access → one task at a time. It warns you when it climbs, and stops when it makes no progress.
- **`/goal`** works until a separate judge, with a clean context, proves that every condition is met.
- **Asks before writing or running**, with the diff on screen. Shift+Tab switches between chat, agent that asks and free agent.
- **Commands run in a sandbox** ([bubblewrap](https://github.com/containers/bubblewrap)): they see the working folder and system programs, not your home (only the Rust toolchain, read-only), and have no network until you type `/net`.
- **`/undo`** puts the files back as they were before the last turn. It uses a separate history and never touches your `.git`.
- **You can steer it while it works**: type, and it reads you at the next step.
- **Shows real speeds**, counted by the server, separately for thinking and writing.
- **Craft notes** ("skills"): 15 short files, picked by the program from your request, two at most. Add your own.
- **MCP without the weight**: every server goes through a single tool, and only the useful functions are shown. A browser ([agent-browser](https://github.com/vercel-labs/agent-browser)) and shadcn are ready to turn on.
- Speaks **English and Italian**, following your system language.

![A page made by Mistral 5 Nano inside Tizzone](docs/page.png)

*Made by Mistral 5 Nano inside Tizzone from a single request, on an RTX 4070 Ti.*

## Install

Linux only for now. You need a recent stable Rust, `git` and `bubblewrap`.

```bash
git clone https://github.com/Paxeel029/tizzone
cd tizzone
cargo install --path .
```

Optional: Chromium or Google Chrome for page checks, `wl-copy` for the clipboard, `python3` and `node` for code checks.

**Ubuntu 24.04 and later** block the kernel feature bubblewrap needs. If Tizzone says it cannot isolate commands, allow it for `bwrap` with an [AppArmor profile](https://ubuntu.com/blog/ubuntu-23-10-restricted-unprivileged-user-namespaces).

## Connect the model

Tizzone talks to any OpenAI-compatible server that supports tool calls. Start yours, then:

```bash
tizzone ~/my-project
```

It looks on local ports 8080, 8090, 8000 and 1234. For anything else, or to let Tizzone start and stop the server, write `~/.config/tizzone/config.json`:

```json
{
  "server": "127.0.0.1:8080",
  "model": "mistral-5-nano",
  "start": "my-server --model /path/to/model --port 8080",
  "stop": "",
  "context": 65536
}
```

Everything is optional. Without `stop`, Tizzone stops only the server it started.

It was developed with Mistral 5 Nano (MXFP4) on a locally modified build of Basalt, with 12 GB of video memory and 64 GB of RAM. Some things need server support and are simply missing without it: live speed uses `/slots`, the reasoning cap uses `reasoning_budget_tokens`. Other models work, but temperature, reasoning levels and limits are tuned for this one.

## Use it without the interface

```bash
tizzone agent --dir ./my-project "the tests fail, find out why and fix the code"
```

The exit code is 0 only if the work finished and the check found nothing broken. `tizzone --help` lists the options.

## Make it yours

| File | What it is for |
|---|---|
| `TIZZONE.md` in your project | A line `check: command` replaces the automatic check with yours |
| `~/.config/tizzone/skills/*.md` | Your craft notes: `# name`, then `when: key, words`, then the text |
| `~/.config/tizzone/mcp.json` | More MCP servers, in the same format as Claude Code |
| `/rules` | Your own rules for the model |

## Limits, honestly

- It is young and was built by one person on one computer (Arch Linux). The automatic tests also pass on Ubuntu, but real use with the model has only been tried on Arch.
- The automatic check finds broken work, not ugly or mediocre work. It cannot see whether a drawing looks like a cat.
- The reviewer and the judge are the same model: they catch many mistakes, not all.
- A program connected through MCP runs **outside** the sandbox.
- Names inside the code are Italian (`scala` = ladder, `verifica` = check, `fuoco` = fire). Comments are in English.

## Name

*Tizzone* (tit-SOH-neh) is Italian for a piece of wood that is still burning: an ember you can carry around.

## License

[Apache 2.0](LICENSE). Built with Claude Code.
