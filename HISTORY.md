# How Cindershift started

Cindershift isn't the first version of this idea. Before it there was a little app I made called RedMode, and it's worth writing down where it came from and why I ended up rebuilding the whole thing.

## Why I made the first one

Same reason Cindershift exists. I kept working late and waking up with headaches that stuck around the next day. I use OLED monitors, and the bright screen at night made it worse. I found that switching to a real red light late at night actually helped, so in early July 2026 I threw together a small tool to do it.

## How RedMode worked

RedMode was a C# app for Windows. It sat in the tray and you toggled it with Ctrl+Alt+R. Under the hood it changed the screen's gamma ramp, which is the curve the graphics card runs every color through on the way to the monitor. To go red it pushed the green and blue parts of that curve down toward zero.

It actually did a fair amount. It had a daily schedule built in, so it would ease into red in the morning, go neutral through the day, then warm back up and go red again at night. It had a pure red mode and an amber mode, a warm bias, and keys to make the red deeper or lighter.

## What was wrong with it

The gamma ramp was the problem. Windows won't let an app push that curve too far from normal, it just refuses the change. So when RedMode tried for a true pure red with green and blue fully off, Windows said no. The code even had a loop that backed off and lifted the green and blue up a little at a time until Windows finally accepted it. Which means it never actually reached true red. It settled for a washed out version and called it done.

On top of that, a gamma curve can only push each color channel up or down on its own. It can't take something blue or green on screen and show it as red instead. So anything that wasn't already red just went dark and you lost it. There was no readable red where the whole screen stays usable.

And it was Windows only, tied to C# and .NET, which was never going to work if I wanted other people on Mac or Linux to use it too.

## How I got to Cindershift

I rebuilt it from scratch in Rust, as a small native app with no runtime to install.

The big change is how it goes red. Instead of the gamma ramp, Cindershift uses the Windows color transform, the same thing behind the built in accessibility color filters. Windows doesn't clamp that one, so it can finally hit a true pure red. And because it works on the whole picture at once instead of one channel at a time, it can also do a readable red, where the screen turns to shades of red but everything stays visible. That readable mode is the one RedMode could never do.

From there it got the things that actually make it comfortable to live with. The red is dim by default instead of a harsh full brightness. The mouse cursor turns red along with the screen, in its own lighter shade with a dark outline so it doesn't blend into the red or get lost. Brightness sits on its own key.

RedMode did its job for a few days and taught me what I actually wanted. Cindershift is that, done right, and built to grow.
