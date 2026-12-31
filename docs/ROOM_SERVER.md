# Room server (opt-in)

Multiplayer is peer to peer over WebRTC by default. A room server is an explicit choice for rooms with more players than peers can carry between themselves. No page uses one unless a setting names it, and a page that names one never falls back to WebRTC.

## Run

    node scripts/room-server.mjs --host 0.0.0.0 --port 8787

Node 22 or newer, no packages. It listens on 127.0.0.1 unless `--host` says otherwise. A page served over https can only open `wss://`: give `--cert file.pem --key file.pem`, or put a TLS proxy in front.

| Flag | Default | Over the limit |
| --- | --- | --- |
| `--room-size` | 64 players | the next one is refused: room is full |
| `--rooms` | 256 | a new room is refused |
| `--connections` | 1024 | HTTP 503 |
| `--message-bytes` | 1048576 | the sender is disconnected |
| `--messages-per-second` | 2000, bursts of 4 s | the sender is disconnected |
| `--bytes-per-second` | 4194304, bursts of 4 s | the sender is disconnected |

A player who reads too slowly loses unreliable messages first, and is disconnected (and reconnects) past 16 MiB queued.

## Use

- One room: add `server=wss://host:port` to the address, for example `?room=abc&server=wss%3A%2F%2Fplay.example%3A8787`. Invite links keep it. Every player needs the same one, because a server room and a WebRTC room of the same name are different rooms.
- A whole site: set `SERVER_URL` in the published copy of `shell/server-config.mjs`. It is empty in git.

The page shows which transport it uses in its lower right corner. If the server cannot be reached, a red notice says so. A connection lost later is retried at the same address.

## What the server sees

Unlike WebRTC, which is encrypted between players, the server can read the messages it passes on. It logs none of them and stores nothing. It knows a room only by the SHA-256 of the game and room name, and a seat by the SHA-256 of a random secret the page keeps. A message to one player goes to that player only. A link with `server=` sends the traffic of everyone who opens it to that server, so host one you trust.
