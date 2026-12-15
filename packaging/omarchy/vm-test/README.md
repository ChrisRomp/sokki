# Testing Sokki in an Omarchy VM

Real Omarchy (Hyprland, the Omarchy shell, PipeWire, Chromium) in the
"Try Omarchy" VM on an Apple Silicon Mac, driven from the Mac. Audio stays on
virtual devices inside the VM: `share/safe-audio.sh` mutes the Mac's
microphone and speakers in the guest and refuses to start if the test
microphone is not silent.

| File | What it does |
|---|---|
| `start-vm` | Boots the VM (4 GB; for a summary-model test e.g. `OMARCHY_QEMU_GPU_MEMORY_MIB=12288 ./start-vm` for the 9B model) with SSH on `localhost:2222` and `<repo>/vm-share` as `~/vm-share`; never next to a Rust build, and stop it right after the test with `./stop-vm` |
| `vm '<cmd>'` | Runs a command in the guest's desktop session |
| `vmshot out.png` | Screenshot of the guest desktop |
| `qmp.py keys super-ctrl-m` / `qmp.py type 'text'` | Keyboard input through QEMU (arrow keys don't arrive; use `j`/`k`) |
| `share/safe-audio.sh on\|check\|off` | Virtual speakers and a test microphone (with a 40 ms speaker echo, like a laptop) |
| `share/browsercall.sh start\|play\|hangup\|cleanup` | A Meet-style call in Chromium as a web app, on the virtual devices |
| `share/fakemeet/` | The call page (mic open, the other people's voices after a delay) |
| `share/meetcall.sh setup\|join URL a\|b\|play\|hangup\|cleanup` | A real call over a real server: guest A (you, recorded) and guest B (the other side, on its own virtual mic and speakers that Sokki never hears) |
| `qmp.py click X Y` | A mouse click at a screen pixel (1400x1050; see below) |
| `scenes/1-install` … `4-dictation`, `scenes/cut` | The scene videos (end of this file); `scenes/v` holds their helpers, and the guest password comes from `$OMARCHY_VM_PASSWORD_FILE` |

Once:

1. `./start-vm &`, wait for the desktop.
2. Add an SSH key for the guest user (`~/.ssh/authorized_keys`), e.g. by typing
   a command with `qmp.py type`, and an SSH host `omarchy-vm`
   (`HostName 127.0.0.1`, `Port 2222`, your guest user and key).
3. Copy `share/*` into `<repo>/vm-share/`, and a test call's `mic.wav` (the
   voice alone) into `vm-share/demo/` and its `system.wav` into
   `vm-share/fakemeet/` (`testdata/generate.py demo_en` writes both; use
   `mic_dry.wav` as `mic.wav`).
4. Build `sokki` for aarch64 (`packaging/docker`), copy it and
   `packaging/omarchy/*` into the guest, run `sokki-omarchy-setup`.

A call: `vm 'bash ~/vm-share/browsercall.sh start 22000'`, answer with
`qmp.py keys super-ctrl-m` then `qmp.py keys ret`, then
`vm 'bash ~/vm-share/browsercall.sh play; bash ~/vm-share/browsercall.sh hangup'`.
The note lands in `~/Documents/Sokki` after the 20 s grace period.

A real call, no accounts needed: a public Jitsi server.
`vm 'bash ~/vm-share/meetcall.sh setup'`, set the screen to 1400x1050
(`vm "hyprctl eval 'hl.monitor({ output = \"Virtual-1\", mode = \"1400x1050@59.98\", position = \"0x0\", scale = 1 })'"`),
then `meetcall.sh join 'https://meet.ffmuc.net/ROOM#config.startAudioOnly=true&config.prejoinConfig.enabled=false&userInfo.displayName=%22A%22' a`
and the same with `b`. Click "Allow" for the microphone in each window
(`qmp.py click`, screenshots with `vmshot`) and unmute with `m`; Sokki asks,
then `meetcall.sh play` speaks both sides and `meetcall.sh hangup` ends the call.

- The VM also gets the Mac's camera (`/dev/video42`, "Mac Camera"). Never
  allow camera access in the guest; `startAudioOnly` asks for the mic only.
- Google Meet turns away anonymous guests from the VM ("You can't join this
  video call"), with or without DevTools or automation flags; a Meet test
  needs a Google sign-in in the guest browser.

Learned the hard way (11 Dec 2026):

- The guest boots at 800x600, and `vmshot` scales that up; `qmp.py click`
  assumes 1400x1050. Set the screen first (the `hyprctl eval` line above);
  `omarchy-restart-shell` sets it back to 800x600.
- A notification's buttons don't react to `qmp.py click` (Omarchy's own
  test notification neither); a click on the card body runs its first
  action, which is what the user's click on "Update" or "Record" does.
- On the VM's Omarchy 4.0 the shell keeps a changed plugin's old code until
  `omarchy-restart-shell`; check a plugin change after that. Quickshell's
  `console.log` doesn't reach the journal: to trace the plugin, append to a
  file with `run(["sh", "-c", "echo \"$1\" >> ~/trace.log", "x", text])`.
- Without the guest's sudo password, `sokki update` (and the notification's
  "Update") gets as far as `[sudo] password for rob:` after building the
  package; `packaging/docker/update-test.sh` covers the install itself.
- The user-local install the tests use: `~/.local/bin/sokki`, the scripts
  from `packaging/omarchy/bin` beside it, the unit with `%h/.local/bin/`
  and `Environment=SOKKI_OMARCHY_PLUGIN=%h/vm-share/pkg/plugin`, the plugin
  copied to `vm-share/pkg/plugin`.

Learned the hard way (12 Dec 2026, a fresh VM on Omarchy 4.6.1):

- A second, fresh VM next to the old one: `OMARCHY_QEMU_GPU_STATE_ROOT=<dir>`
  (its own disk) and `OMARCHY_QEMU_GPU_FACTORY_CACHE=<old>/shell-factory`
  (no new download), plus `OMARCHY_QEMU_GPU_DISK_GIB=40`: `omarchy update`
  refuses to start with less than 10 GiB free, and the default disk has less.
- The first boot asks for keyboard, user name, password (twice), full name,
  email, host name and time zone in a text form, then a confirmation. The
  QEMU window shows nothing to an agent, so type it blind with
  `qmp.py type` / `qmp.py keys ret` and check over SSH afterwards.
- The factory image is a 4.0 development build. `omarchy-channel-set stable`
  then `omarchy update` brings it to the current release (4.6.1 here).
- Anything with `sudo` (the update, `pacman -U`): run it in a floating
  terminal (`setsid -f omarchy-launch-floating-terminal-with-presentation
  '<cmd>; echo $? > /tmp/done'`), and when a `sudo` without a child process
  waits, type the password with `qmp.py type` + `qmp.py keys ret`. Keep the
  password in a file on the Mac with mode 600, never in the repo.
- On 4.6.1 (Hyprland 0.57.2) the VM shows no picture out of the box:
  `grim` returns transparent frames, `wf-recorder` a flat dark frame, the
  QEMU window stays black. Hyprland's renderer gets GLES 3.0 from the VM's
  virgl GPU, not 3.2. Fixed 14 Dec by drawing on the CPU: put these lines in
  the guest's `~/.config/uwsm/env` and reboot
  (`hyprctl dispatch "hl.dsp.exec_cmd(\"systemctl reboot\")"`):

  ```
  export GBM_ALWAYS_SOFTWARE=1
  export LIBGL_ALWAYS_SOFTWARE=1
  ```

  Hyprland's log then says `Renderer: llvmpipe`, and Omarchy turns its
  animations off for a software session. `LIBGL_ALWAYS_SOFTWARE` alone isn't
  enough (stale frames stack up in the bar); `debug:damage_tracking=0` gives
  a black picture. Without a picture you can still test through what the
  shell writes: `dbus-monitor --session
  "interface=org.freedesktop.Notifications,member=Notify"` shows what a
  notification sends, and `~/.local/state/omarchy/notifications/live.json`
  and `history.json` show how the shell took it (`closed_reason`
  `silenced` = held back by Do Not Disturb, `omarchy-shell notifications
  setDnd true|false`).
- Try Omarchy's display sync (`omarchy-native-display-sync`) puts the QEMU
  window's 800x600 back on every Hyprland reload, and Sokki's setup reloads
  Hyprland; `wf-recorder` then stalls ("Failed to copy frame"). Pin the
  size with a named output in `~/.config/hypr/monitors.lua`, which wins over
  the sync's catch-all rule:
  `hl.monitor({ output = "Virtual-1", mode = "1920x1080@60", position = "0x0", scale = 1.5 })`.
- Apps started through `./vm` don't get the session's software-GL variables
  (`vm` copies only Omarchy's, Wayland's, Hyprland's, D-Bus's and Qt's), so
  their windows stay black or transparent. Start windows through Hyprland:
  `hyprctl dispatch "hl.dsp.exec_cmd(\"omawrite\")"`. Chromium also needs
  `--disable-gpu`, or its window stays white
  (`SOKKI_CHROME_FLAGS=--disable-gpu share/browsercall.sh start`).
- Hyprland 0.57 takes Lua in `hyprctl dispatch`:
  `hyprctl dispatch "hl.dsp.exec_cmd(\"foot\")"`,
  `hyprctl dispatch "hl.dsp.dpms({ action = \"on\" })"`.
- A changed plugin needs `omarchy-restart-shell` on 4.6.1 too (KNOWN_ISSUES
  OM12): after installing a new package, restart `sokki` (its start copies
  the plugin), then the shell, or the shell keeps the old plugin code. The
  service itself switches to a new binary only at an idle 5-minute tick, so
  a call right after `pacman -U` still runs the old version.
- Trace the plugin without the screen: a line
  `Component.onCompleted: Quickshell.execDetached(["sh", "-c", "date >> /tmp/plugin-loaded"])`
  in the copy under `~/.config/omarchy/plugins/sokki.meetings/` shows when
  the shell (re)builds it, and which code it used.
- The daemon's update offer without waiting 10 minutes:
  `systemctl --user set-environment SOKKI_UPDATE_FIRST_SECS=3 SOKKI_CLOCK_SECS=5`,
  restart `sokki`, then `unset-environment` the two again. It offers each
  version once.

Not covered here: x86 (the VM is aarch64; `packaging/docker` builds and
tests x86_64 under emulation), and Google Meet, Zoom or Teams behind a login.

The demo video: `./demo` records a whole run in the VM (call, question,
recording, note, naming a speaker, opening the note, dictation) with
`wf-recorder`, sound from a virtual mix of both sides, and timestamps in
`vm-share/demo/marks.txt`; `./edit-demo` cuts it (the note-writing wait sped
up and labelled) into `vm-share/demo/sokki-omarchy-demo.mp4`.

Scene videos (14 Dec 2026): `scenes/` films four short takes, one per
script: `1-install` (the one-liner, sudo and the dictation question
answered, the panel), `2-omarchy` (launcher, menu search, Trigger >
Capture), `3-meeting` (browser call, "Record this call?", recording,
note, naming a speaker, the note in Omawrite) and `4-dictation` (Alt +
Space into Omawrite). They need the software-rendering lines above, the
1080p pin and a fresh guest for `1-install`. `scenes/cut` cuts them into
captioned clips and one full video (see its header). `4-dictation`
plays `vm-share/demo/dictation.wav`:
`say -v Samantha -o d.aiff "Note for the team: the launch moves to Monday. Ben sends the final copy by Friday." && ffmpeg -i d.aiff -ar 16000 -ac 1 vm-share/demo/dictation.wav`.

- The Omarchy menu (Super + Space) lags under software rendering: type one
  key at a time with a short pause, and allow about 2 s per menu level. Esc
  first clears the search; a second Esc closes the menu.
- The first key after a pause gets lost; `v prep` spends it on Shift.
- In Sokki's panel the first arrow key only wakes the cursor; Enter in a
  name field saves, and the row disappears.
- Film with the summary model only in a 12 GB VM
  (`OMARCHY_QEMU_GPU_MEMORY_MIB=12288`); in 4 GB the note says "No summary
  was created".
- Copy the videos out and delete the raw takes and the demo meetings in the
  guest (`sokki meeting delete ID`, `~/Documents/Sokki`) right after.
