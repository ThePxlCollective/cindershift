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

There are two red modes and you switch between them with a key:

- Monochrome red turns everything into shades of red so you can still read and use your screen normally.
- Pure red drops green and blue completely, which is the simplest and most solid version. This is my personal favorite; it is my love child and you can't take him from me. 

## Brightness

Cindershift dims in software instead of leaning on your monitor's own brightness. That matters for two reasons. It works the same on every display, including external monitors that ignore brightness controls, and it can go darker than the hardware usually lets you. It also keeps a lot of screens out of the low brightness range where they start to flicker, which is a known cause of eye strain and headaches.

## Where it's at

This is early. The layout of the app is in place and the daily schedule logic works. From here I'm building out the display hookup for each operating system, the settings window with the curve editor, and the global hotkeys. Downloads for Windows, macOS, and Linux will show up on the releases page once there is something worth installing. 

## How it started

There was a rougher first version of this, a small C# app called RedMode that could never quite get the red right. If you want the backstory on what it did, why it fell short, and how that led here, it's in [HISTORY.md](HISTORY.md).

## License

MIT. Do what you want with it. If you decide to be evil and just change the code to have a blue light only mode, let me know!
