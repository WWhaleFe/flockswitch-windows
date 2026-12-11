# Changelog

## 2.10.3 - 2026-12-11

- While this PC controls another computer, programs that watch the keyboard here (a preview tool on Space, hotkey tools) no longer get the keys first. Shift+Space for Korean/English no longer opened a preview of the file selected in File Explorer, and the key now always reaches the other computer.

## 2.10.2 - 2026-12-07

- Turning on a sharing switch now uses Windows Security confirmation (PIN, fingerprint, face or the current user password) instead of registry writes, saving approval in a local file.
- Fixed approvals not being saved in the Store (MSIX) version.
- Existing registry and Group Policy/Intune allowances remain valid; the app only reads the registry.

## 2.10.1 - 2026-12-06

- Change… for the received files folder opens the standard Windows folder dialog.

## 2.10.0 - 2026-12-06

- Renamed the tab to Clipboard & files. Text sharing also asks the administrator when turned on; computers already using clipboard sharing keep their permission until switched off. Text, images and files are independent.
- Received images can be pasted into File Explorer folders as PNG files while other apps receive images.
- The local received files folder can be changed. Only the last 20 receipts are kept; older copies saved by flockswitch are deleted automatically. The What is sent card is gone.
- General now offers System, Light and Dark themes, applied immediately and included in settings backups, restore and reset.

## 2.9.0 - 2026-12-05

- Clipboard: image and file sharing now have one switch each. Turning one on always asks for administrator approval (UAC); turning it off is immediate and needs no approval. The separate administrator permission card is gone. Turning off leaves the administrator's record in place, and the app asks again on the next turn-on. IT administrators can revoke the record through the registry as before.

## 2.8.0 - 2026-12-04

- Korean/English mode now follows you: the computer the cursor moves to switches to the mode of the one it left (Mac, Windows, Linux with fcitx5, Android). Find the setting on the Keyboard page; it is on by default.
- Security: copied image and file sharing is off by default. This computer's administrator must allow it with administrator rights (UAC) first in Clipboard > Administrator permission, then its sharing switch can be enabled. Text clipboard sharing is unchanged. For existing users, this update turns image and file sharing off until allowed again.

## 2.6.1 - 2026-12-02

- Fix: with this PC as the master, extra mouse buttons such as Back and Forward on the side still worked on this PC after the cursor crossed to another computer. Mouse utilities such as Logi Options+ turn those buttons into new input (another button, scrolling, or a key such as Browser Back or Alt+Left) that this PC let through. While another computer is controlled, buttons, scrolling and keys put in by other programs now go to that computer too. The Browser Back and Forward keys go as the Back and Forward mouse buttons, so they work on a Mac or Linux computer too.

## 2.6.0 - 2026-12-02

- Fix: with this PC as the master, the other computer's cursor now and then got pinned in one corner and would not move however the mouse moved. While crossed, this PC holds its cursor at a spot in the middle of the screen and sends how far the mouse moved from there; a cursor move put in by another program or a device utility shifted the cursor off that spot, and that shift was added to every later move, so the other cursor only went to the corner. Moves are now measured from where the cursor really is, and a cursor that drifted goes back to the spot.
- Crossing: a **Pointer speed** setting. Pick how fast another computer's mouse moves the cursor here, from 50% to 300%. Screens differ, so each computer (subs too) sets its own. 100% is the same as before.
- Clipboard: a **Size limit for files and images** of 100 MB, 250 MB, 500 MB or 1 GB. Subs follow the master's value. The receiving computer needs this version to take files over 100 MB.
- Clipboard: crossing from one sub to the next now carries what was copied on that sub, through the master. Before, the master's clipboard went instead. Nothing goes when "Share between subs" is off.
- Clipboard: Android 2.6 receives files, and sends text, images and files copied or shared on Android to the master. The master passes them on to other subs (other Android devices too).
- Layout map: tiles of a computer with several monitors show a monitor number badge and the monitor's resolution. A long name used to cut off the " · 2" number, so extended monitors could not be told apart.
- Fix: now and then the cursor stuck at an edge and would not move. When the receiving computer refused to take it (locked screen, missing permission, or still marked as controlled), the sending computer tried again every few milliseconds and held the input. A refusal now keeps that computer out of reach for 2 seconds (up to 8 when it repeats) with the reason in the status, and a computer that comes in again is taken. An edge next to a sub that is off no longer only repeats the pass request; after 1 second the cursor goes the other way.
- While Windows shows the lock screen or a UAC prompt it does not take the cursor and tells the sending computer. Programs cannot type into those screens, so the input used to vanish. If it locks while controlled, the cursor goes back at once. Typing the lock screen password is not supported yet.

## 2.5.2 - 2026-12-01

- Fix: Right Shift was not passed on when this PC's keyboard controlled another computer, so Korean double letters (ㄲ ㄸ ㅃ ㅆ ㅉ ㅒ ㅖ) and capitals typed with it came out without Shift. Windows reports Right Shift as an extended key, which the key table did not match.

## 2.5.1 - 2026-11-28

- Fix: the key mapping check box on the Keyboard page made the page wider than the window, cutting off text on the right.

## 2.5.0 - 2026-11-28

- Keyboard: a **Check key mapping** button on the Keyboard page. Pressed on any computer, it opens the **Key mapping check** window on the master, which shows what each other computer gets for the keys you press, in that computer's own names (Windows Ctrl+C is Command+C on a Mac, Mac Command is Ctrl on Linux). The master's keys show as they go to the computer the pointer is on (marked as receiving now), or test them with **Test this computer's keyboard** in the window. On a sub the button tests that sub's keyboard, showing what the master and the other subs get for its keys. While a keyboard is tested its keys and pointer do nothing on that computer; Esc, 30 seconds without a key or closing the window ends it. The master and the sub both need this version.
- Korean letters that need Shift (ㄲ ㅃ ㅒ ㅖ and so on) not being typed on a receiving Mac is fixed in the Mac app 2.5.0 (when typing from this computer on a Mac).

## 2.4.0 - 2026-11-27

- Crossing: on a controlled screen, any edge that touches another computer on the layout now leads there, not only the edge the cursor came in by. A computer wrapped around by the master's monitors (an L) that was entered from the top goes back over its left edge, say, to the monitor that is there. From a sub controlled with the master's mouse, the cursor goes straight on to the sub next to it (the master passes the input on). Both computers need this version; with an older one the cursor goes back only over the edge it came in by, as before.
- Layout: the master keeps the monitors a sub told it, so the sub's tiles keep their arrangement while it is away. Pick a computer's tile and click **Read this computer's monitor arrangement again** to place its tiles the way its monitors are arranged.
- Connect: the pairing box now appears right under the layout map (above the nearby list), so its code and buttons are in reach without scrolling up.
- Keyboard: the **Keys and shortcuts by system** window (top right of the Keyboard page) now has a table of **everyday shortcuts** on macOS, Windows, Linux and Android (copy and paste, undo, switching and quitting apps, search, lock screen and more) and says which keys to press for each modifier mapping. Keys such as Command and Control can be remapped in the Keyboard page's table for each pair of systems and direction.

## 2.3.0 - 2026-11-27

- Layout map: a computer with several monitors now moves as one. Moving one of its monitor tiles moves the others by the same number of cells, so the shape of its monitor arrangement stays as it is. All tiles of the picked computer are highlighted, only the spots where the whole group fits are marked, and an outline of the whole group shows where it would land. Tiles can also be dragged instead of clicked. Saved tiles of a monitor that is unplugged now move along too.
- Fixed: unpairing the master on a sub (for example a Mac) told the master a different reason for closing the link, so the master still held the sub as paired and would not pair with it again.
- Fixed: a computer never forgot a peer that had forgotten it (unpaired while this one was off). The "release all keys" message sent with every closing link was taken for a working session and restarted the check each time. Now two refusals ten seconds apart make it forget the peer, and the two can pair again.
- Fixed: asking to pair again while the other side still held the pairing closed the link at once (its session messages arrived first), so no code appeared. A paired peer that receives a pair request now starts a new pairing.
- After switching networking on, resuming a paused computer or **Find connections again**, the computer dials at once whichever side normally dials first, and drops a backoff that grew while it was off (before, this could take up to 6 to 10 seconds).
- Fixed: a pairing asked for while an earlier link to the same address was still closing was silently dropped, and a pairing was silently cancelled when its link was replaced by the other side's automatic redial. The pairing now carries on over the new link, and is dialled again when there is none.

## 2.2.0 - 2026-11-27

- Layout map is now 6 x 4 (saved layouts keep their places), with one tile per monitor: a computer with two monitors has two tiles ("Name · 1", "Name · 2"), other computers can sit next to a specific monitor, and the cursor crosses only at that monitor's edge and arrives on the matching monitor of the other computer. Click a monitor tile, then an empty cell, to move just that tile. Missing monitor tiles are placed next to the others by how the monitors are arranged.
- **Pause connection** per paired computer (next to **Unpair**, master or sub): the link is closed, the computer is not dialed or accepted and the cursor does not cross to it, but it stays paired and keeps its place. Paused rows and tiles are dimmed and say "Paused"; turning the switch off reconnects at once.
- Keyboard page: a note and a compatibility guide (in **Compare keys by system**) on what works between which systems, what is mapped and what cannot be sent.
- Shift+Space is now a Korean/English key on every sender by default (existing settings get it once; if you turn it off it stays off). The receiver gets only its own Korean/English key once.
- Korean/English from another computer now reaches the Microsoft Korean IME as the Hangul key (VK_HANGUL with scan code 0x72), and the Hanja key as VK_HANJA.
- Reconnecting to a computer on the same network is more reliable: IPv4 is tried before link-local IPv6 and every advertised address is tried, shorter waiting between tries for a computer that is seen on the network, an immediate try when it appears again, the listener is created again after the network changes, and each try and each closed link is logged.
- Keyboard page: one switch, "Switch Korean/English with Shift+Space", turns Shift+Space on or off as a Korean/English key for every direction leaving this computer. Off, Space with Shift held types a space.

## 2.1.1 - 2026-11-27

- When crossing cannot start, it no longer retries constantly: it waits 2 s, up to 30 s, before trying again, and shows the reason.
- Quitting the app, or the app restarting after an update, closes the settings window too.

## 2.1.0 - 2026-11-27

- New settings window: one fixed-size window with a sidebar (Network: Connection and layout, Crossing, Keyboard, Clipboard, This computer; Logitech: Button switching, Shortcut switching, Edge switching, Devices; App: Effects, General) instead of tabs. Pages scroll inside the window, which never changes size by itself; section headers share one height and boxes side by side line up; lime is used only for the "mouse is here" dot and the chosen role. A status card at the foot of the sidebar shows where the mouse is, the network state and the device.
- Layout map (Connection and layout): place the master and the subs on a 5 x 3 grid (click a computer, then an empty cell; master only, subs see it locked). Subs placed side by side now cross directly to each other.
- A switch per paired computer, "Use other computers with this computer's mouse and keyboard" (master only).
- **Find connections again**, and automatic reconnecting after Windows wakes from sleep or the session is unlocked.
- Clipboard page: sharing between subs (through the master), what is sent, the received folder with its last file, and the transfer status.
- Keyboard page, **When switching OS**: key rules for each pair of systems and direction (this PC with a Mac, Linux or Android) - how modifier keys are matched (by function, by position, or unchanged) with an editable mapping table, the Korean/English keys of the sender (several) and the key the receiver understands, Caps Lock held long, the Hanja key, navigation keys and screen capture. A sub's edit goes to the master. **Compare keys by system** window. The old Cmd/Ctrl, Caps Lock, Shift+Space and Hangul-key switches are now these rules; existing settings carry over.
- **Update now** appears whenever a newer version is known (also one the tray app found) and installs at once. The setup and portable versions download, check the SHA-256 and install as before; the Store version has the Microsoft Store download and install the update (Windows may show one Store dialog), and opens the Store page if that does not work.
- Fix: shaking the mouse to find the cursor often did nothing. The shake detector counted the time from the end of the first long stroke, needed strokes of 80 points, watched only the horizontal axis and read the cursor every 25 ms; a quick shake by hand (strokes of 30 to 100 points) never lasted long enough. It now counts from where the movement began, takes strokes of 30 points, watches both axes and reads every 10 ms while shake detection is on.
- The Logitech edge switching and network edge crossing use the layout, so a sub can cross to a neighbouring sub when waiting at an edge too.

## 2.0.1 - 2026-11-27

- A settings import from a 2.0 test build that fails no longer resets all settings to the defaults; it is logged and tried again at the next start.
- Agreeing to the network cautions while sharing is already on now hands the screen edges to network crossing (the Logitech edge switching turns off), as switching sharing on does.

## 2.0.0 - 2026-11-26

- Network sharing of mouse, keyboard and clipboard between a master and up to three subs, with pairing and screen layout. Logitech features remain available. Enabling network sharing takes the edges; enabling Logitech edges pauses network crossing. Refreshed settings UI. Mac Caps Lock and Shift+Space can switch Korean/English on Windows; configure these on the Mac. Upgrades 1.x in place, preserving settings, startup, Store identity and updates; imports test-build network settings and pairing identity once.

## 1.10.0 - 2026-11-19

- **Restore the wheel mode on return**: when the master mouse comes back, flockswitch puts its wheel back to the ratchet or free-spinning mode it had on this computer. After switching to another device with the wheel mode-shift button, a press there before flockswitch had taken the button (in the moments after the mouse arrives, for example on Android) made the mouse flip its wheel by itself, and the mouse came back that way. The mode is remembered while flockswitch holds the button, so a change made in Logi Options+ is kept as the new one, and it is kept on disk (`wheel-mode.toml`) for after a restart. Only the wheel mode is written (SmartShift 0x2110 / 0x2111), not the SmartShift sensitivity. On by default, with a switch in Settings → Switching → wheel mode-shift button and `set keep_wheel_mode true|false`; it acts only while that button switches
- **Buttons taken back sooner**: when the master mouse links again, its buttons are taken 0.25 s later instead of after 1.5 s; a divert the mouse does not confirm is tried again 2 s later instead of at the next 30-second check; and a mouse that does not answer no longer makes each of the other buttons wait out its own timeout

## 1.9.0 - 2026-11-12

- **Less memory while it runs all day**: the notification-area icon no longer keeps a list of its hover and click events that nothing reads and that grew for as long as flockswitch ran. The drawing for the edge countdown and find the cursor starts with the first effect instead of at start-up, the daily look for updates no longer copies the settings every second, and room taken by a burst of mouse reports is given back once they are handled
- Tidier code: unused code and duplicate helpers are gone. How flockswitch works and looks, its settings file and its commands stay the same, so settings from 1.8.0 load unchanged
- README: Bluetooth is marked as tested

## 1.8.0 - 2026-11-10

- **Each edge countdown effect has its own settings**: ring, semicircle, bar, pulse, laser, vortex, scan and liquid each keep their own colour and size, and the ring, semicircle and bar their own direction (the ring and semicircle also their own shrinking away). Choosing "Both ways" for the ring no longer changes the bar. Switching the effect in Switching → Edges shows that effect's settings, and the preview uses them. On the command line: `set edge.ring.color #FF3B30`, `set edge.bar.size 125`, `set edge.semicircle.direction both`, `set edge.ring.shrink true`; the older `set edge.anim_color` (and `anim_size`, `anim_direction`, `anim_shrink`) changes the chosen effect, or every effect when none or Random is chosen. Settings from earlier versions give every effect the colour, size and direction they had. In the settings file each effect is a `[edges.effects.<name>]` table, the same on macOS and Linux, so backups move between them; the old `anim_*` keys are still written for the chosen effect
- **Random shows the variety**: each countdown picks an effect with its own colour and size, and also a random direction (ring, semicircle, bar) and a random shrinking away (ring, semicircle). A specifically chosen effect keeps its saved direction and shrinking
- **Settings backup**: shorter buttons, **Save**, **Load…**, **Manage…** and **Open folder**, and the number of saved files (3/10). At most 10 files are kept in Documents\flockswitch: at 10, Save writes nothing and says so in red, with a link to Manage. **Manage…** lists the files newest first with their date; each can be **renamed** in its row (up to 60 characters, none of / \ : * ? " < > |, no names Windows keeps for devices such as CON or NUL, never over another file; it stays a .toml) or **deleted** after a second click, to the Recycle Bin (the note says when a file had to be deleted for good). The ⓘ explains the limit, managing and copying files to another computer
- **Settings window**: opens 1020 tall, and when the page shown is taller than the window (on the General tab with every find-the-cursor option on, say) the window grows once to fit, up to the screen's height. It never shrinks a window you made larger, and the size it grows to is kept when the window moves to a monitor with other scaling

## 1.7.1 - 2026-11-10

- Haptics is back in its own card under Find the cursor in the left column, as on the Mac; in 1.7.0 it sat at the top of the language card and broke the layout
- More room between rows and the lines between them. Rows with a segment bar or buttons on the right (size, language, shortcut) sat almost on the line below, because the control pulled the row's height in; now the space above and below is even
- The settings window opens 960 tall to fit the extra room, so the General tab still fits without scrolling

## 1.7.0 - 2026-11-10

- **Settings backup** (Settings → General): **Save** writes the settings as `flockswitch-settings-<computer>-<date-time>.toml` into Documents\flockswitch, **Load…** lists the files there, newest first, and after you confirm loads the one chosen (a file that is not a flockswitch settings file, or has a value this version cannot use, is refused with the reason), and **Open folder** opens that folder in Explorer. A file saved by the macOS or Linux version loads too: settings Windows does not have are passed over, and a shortcut Windows cannot use (one with ⌘) is left empty. Channels are set per computer, so check them after loading on another computer
- Find the cursor by shaking: it now takes shaking back and forth without a break for a time you choose, **0.5 / 1 / 1.5 / 2 s** (`set locate.shake_time 1000`, the default), and optionally only while **Ctrl**, **Alt** or **Shift** is held (`set locate.shake_key ctrl`). A brief jiggle or ordinary movement no longer brings it up
- Shortcuts: a round ⓘ beside the shortcut settings (Switching → Shortcuts, and the find-the-cursor shortcut) tells which combinations Windows allows (Ctrl or Alt, with or without Shift, plus a letter or number; an F key alone or with modifiers) and which it does not (Windows key combinations, ones another app has registered; Ctrl+Alt may type characters on some layouts). The rule under the shortcuts moved into it
- Settings window: moved to a monitor with other scaling, it keeps its size instead of growing far too large (its size limits were kept in the first monitor's pixels); the haptics window keeps its size too
- Updates: **Check now** that finds a new version offers **Update now**, which installs it in the background (through the Microsoft Store for the Store version, from GitHub otherwise), whatever the automatic switches say. A new version the tray app already found is offered at once, and a failed check or install says why. The explanation moved into an ⓘ beside the title
- General tab: haptics is a row in the card with the language and start at login, so the tab still fits the window. **Show log** is gone (the log is still written)

## 1.6.0 - 2026-11-10

- **Automatic updates**: Settings → General → **Updates** shows the version, has **Check now** / **Update now**, and two switches, **Check for new versions automatically** (at start and once a day) and **Install new versions automatically** (`set check_updates`, `set auto_update`). The tray menu offers a new version too
  - Microsoft Store version: asks the Microsoft Store and installs the new version in the background; flockswitch closes for a moment and starts again
  - Setup and portable versions: look at the GitHub releases, check the downloaded file against the release's SHA256SUMS.txt, then run the setup program quietly or, portable, swap the program file and start again
- The haptics window's 'Feel' button is now called **Test**
- Releases include SHA256SUMS.txt
- Privacy policy: the update check and download are the only internet connection

## 1.5.0 - 2026-11-10

- Haptics window: each situation on one line (name, pulse, Feel, switch), and 'use haptics / strength' set apart from the situations with more room between rows
- Haptics settings tidied: the pulse as the mouse leaves and the one when it is back are switched on and off on their own, each with its pulse beside it. Waiting at an edge offers **Rising / Even**; the edge waveform, which went unused by default, is folded into that choice (`set haptics.arrive true|false`)
- **Feel**: the haptics window plays the chosen pulse on the mouse at the chosen strength, leaving the mouse's own strength as it was
- The window says plainly that only a Logitech mouse with a haptic motor (currently the MX Master 4) vibrates
- Random pulse: choose **Random** for the leaving or arriving pulse and each one is a different pulse the mouse offers
- Effect size: the edge countdown and the find-the-cursor highlight each have a size, 75 to 150% (`set edge.anim_size`, `set locate.size`; 50 to 200% on the command line)
- A more consistent settings window: buttons, drop-downs and segment bars share one height, buttons a minimum width, row labels one weight, and the other-colour button is round like the rest. On the General tab the haptics summary moved to the right column, so the tab fits without scrolling

## 1.4.0 - 2026-11-09

- Effect colours: the screen-edge countdown and the find-the-cursor highlight each have their own colour (seven ready-made, any other from the picker). `set edge.anim_color #0A84FF`, `set locate.color #34C759`
- Random effects: choose **Random** for the edge countdown or the highlight and each one shows a different effect
- A larger settings window (840×840 to start, 760×640 to 1200×1100) with two columns on the Switching and General tabs; the Switching tab fits without scrolling at the default size

## 1.3.0 - 2026-11-09

- Settings window: its size stays within fixed limits (540×680 to start, 480×580 to 680×820), it no longer maximizes, and it keeps its size when you change tabs (a long page scrolls inside). The General tab gains Show log and Reset settings
- Haptics window: **Haptics Settings…** on the General tab opens a modal window with on/off, strength and the waveforms for switching, arrival and waiting at an edge, closed with Apply (stay open), OK (save and close) or Close (revert). A waveform you apply is played once
- Screen-edge countdown: while the cursor waits, a yellow effect runs down near it and the switch happens as it vanishes. Choose ring, semicircle, bar, pulse wave, neon laser, particle vortex, cyber scan or liquid, with direction, shrink and preview. Moving away calls it off at once. Drawn in click-through windows that follow each monitor's scaling
- Option to switch at a screen edge **only while Ctrl is held** (`set edge.control true`)
- Rising haptics: while waiting at an edge the pulses get quicker and stronger, with one more as it switches
- Find the cursor: a pulse ring, radar or spotlight around the cursor, from a shortcut, when the mouse arrives from another computer, or when it is shaken (Settings → General)
- Receivers: devices that answer slowly while waking are read again, stale entries for a device that moved to another slot go away, a device that reports no wireless ID is no longer listed under an empty one, and offline paired devices are looked for more often while no mouse has been found
- A device without switching is no longer read again forever

## 1.2.0 - 2026-11-08

- Haptics on a mouse with a motor (MX Master 4, HID++ feature 0x19B0): a pulse as the mouse is switched away and one when it comes back here, and short pulses while the cursor waits at a screen edge to switch (Settings → General → **Haptics**; both can be turned off). The strength follows the haptics setting in Logi Options+. A mouse without a motor is simply quiet; `list` shows the waveforms a mouse offers, and `set haptics.switch_waveform`, `haptics.arrive_waveform`, `haptics.edge_waveform` choose them (0-14, 27)
- Haptics: the strength can be chosen (Settings → General → Haptics: Options+'s own setting, or 25/50/75/100 %). A chosen strength goes to the mouse at once, with a pulse to judge it by, and is applied again whenever the mouse is here, since the mouse forgets it when it loses power; `set haptics.intensity <0-100>`

## 1.1.0 - 2026-11-08

- Switching at the screen edge, as Logi Flow does but without a network: rest the cursor against an outer edge of the screen for a moment and the group and the master mouse go to the channel set for that side (Settings → Switching → **Edges**: each side's channel, the time at the edge from 0.3 to 2 s, and whether the cursor is put at that edge when the mouse comes back). Each computer watches only its own screen; the corners do not count, nor does an edge that continues onto another display.
- Settings: the channel rows of the buttons, the gesture directions and the screen edges now start with a gray **Off** segment, which replaces the on/off switch above each of them. Gray, not the accent colour, so a chosen Off reads as switched off
- Command line: `set edges true|false`, `set edge.left|right|top|bottom <1-3|none>`, `set edge.dwell <ms>`, `set edge.cursor true|false`

## 1.0.2 - 2026-11-03

- Microsoft Store version: after an update, flockswitch starts again by itself, quietly in the notification area. Installing a Store update (also the automatic one) closes the running flockswitch, and until now the button did nothing until the next login. The setup program here already restarted it

## 1.0.1 - 2026-11-03

- flockswitch starts quietly as the ⇄ icon in the notification area, also the first time and at every login: no settings window opens. Open it from the icon's menu (**Settings…**) or by starting flockswitch again. Hovering the icon shows what it found (or the mouse it is looking for)
- Start at login passes `tray --login`, so a second copy started at login (for example the Store version next to the download) never opens the settings window either. An existing start-at-login entry is updated on the next start

## 1.0.0 - 2026-11-02

- First version for the Microsoft Store (as Flockswitch, by WWhaleFe), the same program as the download here. In the Store version, start at login is managed by Windows: on from the first start, switched in Settings → Apps → Startup (the General tab opens it)
- The first start opens the settings window, and while no mouse is found its header names the one flockswitch needs (Logitech MX Master 3 or 4)
- `flockswitch list` also shows the version and whether it runs as the Store package

## 0.4.4 - 2026-11-02

- “Go to channel”: this PC's own channel is locked as soon as flockswitch starts. In 0.4.3 it was only found after the first press or after the mouse reconnected, so until then every channel could be chosen
- “Go to channel”: this PC's own channel is drawn as a grayed-out, sunken box, so it is clearly not available

## 0.4.3 - 2026-11-02

- Switching: each button (and each gesture direction) now goes to one channel, “Go to channel” (이동할 채널), instead of stepping through several. Settings are kept per computer, so choose on each PC where it goes; this PC's own channel is shown but cannot be chosen. Settings from earlier versions keep working and show where a press goes from this PC

## 0.4.2 - 2026-11-02

- Settings window: opens again on PCs where it did nothing (seen with Intel UHD 620). It now draws with Direct3D 12 only instead of also trying Vulkan, whose Intel driver could hang without an error
- Settings window: if nothing is on screen after 8 seconds, it starts again with OpenGL, and says so if that does not work either; a stuck window no longer keeps "Settings…" from doing anything
- Settings window: when it cannot start because its local port is reserved or blocked (Hyper-V, WSL, Docker), it says so and logs why, instead of quitting silently

## 0.4.1 - 2026-10-31

- Keyboard shortcuts: one per channel (Settings → Switching → Shortcuts, off until turned on; Ctrl+Alt+1 / 2 / 3 until changed). Pressed on any keyboard, they send the group and the master mouse to that channel. Only devices on this PC can be moved. Registered with Windows (no administrator rights); while you set a new one the shortcuts pause, so pressing it records it instead of switching
- Command line: `set hotkeys true|false`, `set hotkey.<1-3> <keys|none>`
- Settings → General and the README say which mice flockswitch was built and tested with (MX Master 3 and 4); other Logitech mice are not tested yet

## 0.4.0 - 2026-10-31

- flockswitch for Windows now has its own repository (WWhaleFe/flockswitch-windows), prepared for the Microsoft Store; the macOS version moved to WWhaleFe/flockswitch-mac. Switching, devices and settings are the same as 0.3.5, and existing settings are kept
- Removed for the Store: the in-app update check and download (new versions come from the Store or the releases page) and "Report to the developer". flockswitch makes no internet connections
