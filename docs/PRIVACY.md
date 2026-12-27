# Privacy

## While a task runs

The first time, Sky-Dev asks once whether it may use the computer, and says what
it sends and to whom. Nothing is captured or sent before you press Allow. It does
not ask again. If you choose a model from another provider in the settings later,
what it sees goes there instead. You can take the permission back in the settings.

Then, for each step of a task, it sends the provider of your Planner model:

- what you typed
- a picture of every display that changed, made smaller
- the name of the front window and its app, and the names and contents of its
  controls

In Background mode it sends the picture and the controls of the one window it
works in, and nothing of the rest of your screen.

If the model asks for a window that is not open, it gets the titles of up to 15
windows that are.

The provider of your Decider model gets what you typed, a description of the step
and the names of the app and window. It gets no pictures.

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

## On the Models page

Sky-Dev contacts the providers you connect when you press a button:

- **Paste key, Connect, Test connection** and choosing a model ask for the list
  of models. OpenRouter is also asked whether the key is valid.
- **Test model** sends a small made-up picture or question. Your provider charges
  for it, usually less than a cent.

## On this computer

Windows can keep a history of the clipboard. If yours is on, delete the key there
after pasting it (Windows+V).

Your choices and token counts are kept in a file on this computer. Keys are not in
it: they are in your computer's password store.

Outside a task, Sky-Dev takes a picture of your screen only when you press a button
in Doctor. It shows it to you and keeps it in memory until you close the page.

It writes a local log with its version, your operating system, the result of each
check, how long each step took and any errors. It holds neither your screen nor
what you typed. Logs are deleted after seven days.

There is no telemetry.

This page changes with each phase, so that it always describes what the app really
does.
