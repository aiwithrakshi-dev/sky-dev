# Privacy

## While a task runs

The first time, Sky-Dev asks once whether it may use the computer, and says what
it sends and to whom. Nothing is captured or sent before you press Allow. It does
not ask again. If you choose a model from another provider in the settings later,
what it sees goes there instead. You can take the permission back in the settings.

Then, for each step of a task, it sends the provider of your Planner model:

- what you typed or said, as text
- a picture of every display that changed, made smaller
- the name of the front window and its app, and the names and contents of its
  controls

In Background mode it sends the picture and the controls of the one window it
works in, and nothing of the rest of your screen.

If the model asks for a window that is not open, it gets the titles of up to 15
windows that are.

The provider of your Decider model gets what you typed or said, a description of
the step and the names of the app and window. It gets no pictures.

Everything goes straight to the provider, never to us. What the provider keeps
depends on your agreement with it.

Left out are:

- password fields, whose contents are never read
- the windows of known password managers, which are blacked out. The list is in
  `crates/platform/src/secrets.rs`, and an app that is not on it is not left out
- Sky-Dev's own panel and drawings

Everything else on your displays can be in the pictures. Close what you do not
want to share. Your own list of apps to leave out comes in Phase 7.

While a task runs, Sky-Dev also notices that you use the mouse or keyboard, so
that it can pause or stop. It does not know or record which keys, other than Esc.

Pictures are kept in memory until the task ends and are never saved. The start of
what you typed is saved on this computer as the task's name on the Usage page.

## When it listens

The one Allow covers the microphone. You can take that part back by itself in the
settings. Sky-Dev does not listen until you have allowed it and have chosen a
Transcriber model. After that the microphone is open:

- when the bar opens or you press its microphone button, until you have made a
  request or nobody has spoken for 20 seconds
- while a task runs, to hear "stop", "pause" and "continue"
- while you hold the talk shortcut

The bar shows when Sky-Dev listens, and its microphone button turns listening
off. The first two can be switched off in the settings. Your system's own switch
for the microphone still counts: a Mac asks you the first time, and Windows has
it under Privacy in its settings.

While the microphone is open, Sky-Dev measures on this computer how loud the
sound is, and nothing else. Sound that is no louder than the room is dropped
here and goes nowhere. So is anything shorter than a word. Each longer stretch
that is louder, up to 30 seconds, is sent as a recording to the provider of your
Transcriber model, which sends back the words.

Sky-Dev cannot tell speech from other loud sound, or your voice from another
one. So the provider also gets what people near you say, and what a video says,
while the microphone is open.

A recording is held in memory until the provider has answered. It is never saved.
The words are shown in the bar when Sky-Dev did not simply do what they said.
A request you say is then handled like one you type: it goes to your Planner and
Decider, and its start is saved as the task's name on the Usage page.

If more than 12 stretches of sound come within a minute, Sky-Dev stops listening
and says so. That is a room full of sound, not requests.

## On the Models page

Sky-Dev contacts the providers you connect when you press a button:

- **Paste key, Connect, Test connection** and choosing a model ask for the list
  of models. OpenRouter is also asked whether the key is valid.
- **Test model** sends a small made-up picture or question. For a Transcriber it
  sends one second of a tone that Sky-Dev makes itself. The microphone is not
  used. Your provider charges for it, usually less than a cent.

## On this computer

Windows can keep a history of the clipboard. If yours is on, delete the key there
after pasting it (Windows+V).

Your choices and token counts are kept in a file on this computer. Keys are not in
it: they are in your computer's password store.

Outside a task, Sky-Dev takes a picture of your screen only when you press a button
in Doctor. It shows it to you and keeps it in memory until you close the page.
Doctor's microphone check opens the microphone for three seconds when you press
its button, and says how loud it was. It keeps and sends nothing.

It writes a local log with its version, your operating system, the result of each
check, how long each step took and any errors. For speech it notes how long it
was and what kind of thing Sky-Dev did about it. It holds neither your screen
nor what you typed or said, nor the name of your microphone. Logs are deleted
after seven days.

There is no telemetry.

This page changes with each phase, so that it always describes what the app really
does.
