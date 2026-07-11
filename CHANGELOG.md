# Changelog

All notable changes to Cindershift, newest first. Dates are when each version
was released.

## v0.3.5

- Fixed: `cindershift location status` (and the message when you set a location)
  showed a west longitude with an E. A place like New York now reads
  40.7128 degrees N, 74.0060 degrees W instead of a negative number with an E.
  Latitudes south of the equator read S, longitudes west of Greenwich read W.

## v0.3.4

A Windows correctness pass. No new features, just making the app honest and
harder to break.

- Setting a location is clearer and more private. You can type coordinates
  directly and Cindershift stays fully offline. If you type a place name or
  postal code instead, it tells you right there that pressing Set sends just
  that text to OpenStreetMap to look up the spot, and it only ever does that
  when you press the button. The first-run tour now lets you skip location from
  the start, so you are never pushed online to finish setup. Earlier wording
  that said nothing ever leaves your machine was wrong when you used the place
  lookup, and that is fixed.
- Opening Settings no longer risks leaving your screen tinted. The lookup runs
  in the background so the window never freezes, and `cindershift settings`
  starts the app properly first, so Cancel, close, Save, and Quit always put
  your screen back the way it was.
- Your settings file is safer. Cindershift checks the numbers make sense before
  using them, writes the file in a way that cannot be left half-written, and if
  a file is somehow corrupt it keeps a copy for you instead of quietly wiping it.
- Better warnings when something cannot work. If two actions grab the same
  shortcut, or Windows refuses one, Settings now says so. Binding a mouse side
  button no longer also fires its old action. And if red modes cannot run on
  your PC, Settings says that plainly instead of only recoloring the cursor.

## v0.3.3

- Day cycle now tells you what it is doing. The hint under the mode toggle shows
  your sunset time and explains that Day cycle is neutral during the day and only
  warms and dims around sunset. Before, a neutral daytime screen looked like Day
  cycle was doing nothing; now it is clear it follows the sun, not the clock.

## v0.3.2

- Fixed: in Day cycle mode, the live preview and what actually got applied could
  disagree once a location was set. The preview used fixed clock times while the
  running app used your location's real sunrise and sunset, so saving Day cycle
  looked like it snapped back to normal. Both now use your location's sun times,
  so what you see in the preview is exactly what gets applied.

## v0.3.1

- Fixed: saving a Constant warmth/brightness had no effect once a location was
  set. The app was applying the location's day cycle instead of your held value,
  and at midday that is neutral daylight, so it looked like your setting reverted
  the moment you closed Settings. Constant now holds exactly what you set; Day
  cycle still follows your local sun.

## v0.3.0

- The screen now stays completely untouched until you turn the effect on by
  adjusting something. On a fresh install nothing is changed at all.
- A fresh install defaults to Constant at neutral daylight (6500K, full
  brightness), which changes nothing, instead of Day cycle.
- Added "Restore original screen" to the tray menu: it puts the screen back and
  turns the effect off until you adjust it again.
- The first-run tutorial now asks for your postal / ZIP code so Day cycle can
  follow your local sunrise and sunset. It is scoped to your country so a code
  like 90210 resolves in the right place, and nothing about you is tracked.

## v0.2.0

- Added a first-run tutorial: a short set of slides inside Settings, replayable
  anytime from a Tutorial button.
- Quitting now restores your screen to exactly how it was, per display.
- Tapping a locked slider in Day cycle switches to Constant so it is not mistaken
  for broken.

## v0.1.1

- The executable now carries the Cindershift icon, so it shows properly in
  Explorer, the taskbar, Windows search, Task Manager, and on shortcuts.
- The setup window now appears reliably on first run, with the right colors and
  layout and no stray console window.
- Shortcuts land on your real desktop (including OneDrive-backed desktops).
- Clicking the icon opens Settings and keeps a single instance; it runs quietly
  in the tray at login.
- Added a Quit button in Settings and a Quit item in the tray menu.
- Brightness hotkeys (Ctrl+Alt+Up/Down) repeat when held, and the change sticks.

## v0.1.0

- First Windows release: daily warmth and brightness cycle, three true red-light
  modes, a matching red cursor, the tray icon, and the settings window.
