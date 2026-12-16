# deploy: the home brain on Max's phone

The `home` brain (`dev/serve home 4320`) is the deployed one. Cloudflare's tunnel on this machine carries `harness.maxeonyx.com` to it, with Cloudflare Access in front, and Chrome on Android installs the face as an app.

`demos/deploy/run.sh` shows the face as the phone reaches it, on the scripted model, free, in about 30 s: a test brain behind `access.mjs`, a stand-in for the tunnel and Access that terminates TLS on another port and forwards to the brain over plain HTTP, as cloudflared does. On a phone-sized Chromium it prints Chrome's installability errors (none: `{"installabilityErrors":[]}`), then expires the session and shows the page leaving for the login (`302 GET /wiring`, `302 GET /`).

## The tunnel

`/etc/cloudflared/config.yml` already has the entry, above the final `http_status:404`:

```yaml
  - hostname: harness.maxeonyx.com
    service: http://127.0.0.1:4320
```

Cloudflare terminates TLS; the brain serves plain HTTP on loopback, and `curl http://127.0.0.1:4320/wiring` answers 200. WebSockets (`/link`, `/dictation`) pass through the tunnel with no setting.

## Access

A self-hosted application for `harness.maxeonyx.com`, the whole domain with no path, and one Allow policy: Max's email. It already answers: an unauthenticated request gets a 302 to `shiny-union-cf1b.cloudflareaccess.com`.

- **Session duration:** long, say 1 month. Each expiry is a login on the phone. When one expires, the page notices at its next dropped link and reloads into the login.
- **Icons, if needed:** if the installed app's icon carries a small Chrome badge, Chrome installed a shortcut rather than an app, because Access turned away the fetch of its icon. Then add a second self-hosted application for the paths `harness.maxeonyx.com/icon.png` and `harness.maxeonyx.com/page/manifest.webmanifest`, with one Bypass policy for everyone. Neither holds anything private.

## Who else can reach the brain

The brain listens on 127.0.0.1 and answers only this machine, so nothing on the network gets around Access. Anything else reaches it through a proxy on this machine that terminates TLS: the tunnel, or a Caddy whose config lives on the machine.

## On the phone

Open https://harness.maxeonyx.com in Chrome, log in, then ⋮ → **Install app** (or **Add to home screen** → Install). It opens standalone, with no browser bar.

## After a reboot

`harness-home.service` is a durable user unit (`~/.config/systemd/user/harness-home.service`, enabled for `default.target`), and lingering is on, so it starts at boot before anyone logs in, on the last build that opened (`~/.local/share/agent-harness/home/build`) with the flags it was served with. It restarts after a crash too. To change its flags, stop it and run `dev/serve home 4320 FLAGS...` again.
