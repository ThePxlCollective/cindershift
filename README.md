# Cindershift

I built this because working late kept giving me headaches that carried into the next day. I use OLED monitors, which look incredible but I've found that they make it worse. I discovered that switching to a real red light at night actually helped. I ended up trying several apps but they all just throw a red tint over your screen, which doesn't really do much. I wanted the real thing.

Cindershift shifts the color and brightness of your screen through the day so your eyes aren't getting hit with blue light late at night. You set your location, pick how warm and how dim you want it at different points in the day, and it handles the rest in the background. When you really need it, one key drops your whole screen into a true red light mode. Not a filter sitting on top, the actual light coming off the display.

It stays out of your way. Small, quiet, and you can bind everything to whatever keys you want, even extra mouse buttons (I am a slut for mouse buttons)

## What it does

- Shifts warmth and brightness automatically through the day, based on where you are
- A true red light mode you trigger whenever you need it, not a red tint layered over the screen
- Brightness you can drop lower than your monitor normally allows, which also helps with the flicker some screens get at low brightness
- Bind any action to any key, or to the extra buttons on your mouse
- Lives in the tray and stays quiet until you want it

## About the red light mode

This is the part I cared about most. A red tint drawn on top of your screen doesn't do much, because the screen is still pushing out all the blue and green light behind it. Cindershift changes the actual signal going to your display so the green and blue basically stop, and what is left is real red light. On an OLED those pixels put out nothing extra, so the red comes through clean. Blue light late at night is the thing that messes with your sleep, and for me my head, so cutting it is the whole point.

There are three red modes and you cycle through them with a key:

- Monochrome red turns everything into shades of red so you can still read and use your screen normally.
- Pure red drops green and blue completely, which is the simplest and most solid version. This is my personal favorite; it is my love child and you can't take him from me. 
- Amber is monochrome's softer cousin. Same readable idea, but it lands on a warm amber glow instead of a hard red, which is gentler on the eyes.

## Brightness

Cindershift dims in software instead of leaning on your monitor's own brightness. That matters for two reasons. It works the same on every display, including external monitors that ignore brightness controls, and it can go darker than the hardware usually lets you. It also keeps a lot of screens out of the low brightness range where they start to flicker, which is a known cause of eye strain and headaches.

## Where it's at

Windows is ready to use. The daily warmth and brightness cycle, all three red modes, the red cursor, the tray icon, and the settings window are working. macOS and Linux are still stubs I'm building out, so for now this is Windows only. Downloads show up on the releases page.

## Install (Windows)

Grab `cindershift.exe` from the [latest release](https://github.com/ThePxlCollective/cindershift/releases) and run it once from a terminal to set it up:

    cindershift install

That copies it somewhere stable and turns on launch at login. From then on it just lives in the tray. To start it right away without logging out and back in:

    cindershift

To turn it off for good, quit it from the tray (or Ctrl+Alt+Q) and run `cindershift autostart off`.

## Keys

- Ctrl+Alt+R cycles the red modes: off, monochrome, pure, amber
- Ctrl+Alt+Up and Ctrl+Alt+Down make the screen brighter or dimmer
- Ctrl+Alt+Q quits and puts your screen back to normal

Right-click the tray icon (or double-click it) for Settings. In there you choose Day cycle, where the screen shifts through the day on its own, or Constant, where it holds one warmth and brightness you set. You can also flip on a red mode from the swatches without touching the keyboard.

## Build from source

You need Rust. Then:

    cargo build --release
    ./target/release/cindershift install

## How it started

There was a rougher first version of this, a small C# app called RedMode that could never quite get the red right. If you want the backstory on what it did, why it fell short, and how that led here, it's in [HISTORY.md](HISTORY.md).

## License

MIT. Do what you want with it. If you decide to be evil and just change the code to have a blue light only mode, let me know!
