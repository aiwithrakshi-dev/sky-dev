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
  controls, also of menus that are open
- where your pointer is and what it is on, when you ask for something. So Sky-Dev
  knows what you mean by "this"

In Background mode it sends the picture and the controls of the one window it
works in, and nothing of the rest of your screen. If that window was closed or does not
answer, it sends no picture at all.

If the model asks for a window that is not open, it gets the titles of up to 15
windows that are.

The provider of your Decider model gets what you typed or said, a description of
the step and the names of the app and window. The description names the control, and for
Enter also what is written in it. It gets no pictures.

Everything goes straight to the provider, never to us. What the provider keeps
depends on your agreement with it.

Left out are:

- password fields, whose contents are never read
- fields in the front window that are called "verification code", "PIN" or something
  like it, in English and in the common words of about thirty other languages. Their
  contents are not read, and they are black in the pictures. A field that was for a
  password stays one when the page shows what you typed. A field that is only called
  "Code", and a row of boxes for one digit each, are left out if the same window says
  that a code was sent. Beside a city or an address, "PIN code" is a postal code, and
  is read. [SECURITY](SECURITY.md) says more
- the windows of known password managers, which are blacked out, whatever they are
  called in your language. The list is in
  `crates/platform/src/secrets.rs`
- the apps that you put on the list on the Privacy page. Where one of their windows can
  be seen on your screen, the picture is black. They are not read or listed. As soon as
  there is one app on the list, the messages that your system shows are left out as well,
  because nobody can tell which app they are from
- Sky-Dev's own panel and drawings

Everything else on your displays can be in the pictures. Close what you do not
want to share, or turn on **private mode**.

### Private mode

You choose one app on the Privacy page. Then nothing else is in the pictures. Other
windows, the desktop and the taskbar or the Dock are black. Where a message comes in, or
where another program only draws something over the app, the picture shows the app without
it. The provider is not told which app it is that cannot be seen, only that one is hidden.
Sky-Dev does nothing in it either. A menu or a dialog of the chosen app belongs to it.

On Windows, a window with round corners shows a few pixels of what is behind it. If you
choose File Explorer, its folders can be seen, and not the desktop or the taskbar. Two
programs that people call by one name, such as the old and the new Outlook, are one app
here.

A change holds from the next picture on, also in the middle of a task.

Fields are only found where an app tells what is in its window. On a Mac, Chrome and many
other apps that are made of web pages say little about it. There, a field for a code may
not be recognised, and what is in it can be in the picture. Passwords themselves are
shown as dots.

While a task runs, Sky-Dev also notices that you use the mouse or keyboard, so
that it can pause or stop. It does not know or record which keys. It only learns whether
one was Esc, or one of those that lead to another app, such as Alt and Tab together.

## In a guide

You do the steps yourself, so Sky-Dev has to notice when one is done. For that it
uses where you click, that you press some key, and what becomes of the control it has
marked. As in the other modes, it only learns whether a key was Esc or one that leads to
another app. It also asks your system how long ago the mouse, the keyboard or a touch
screen was last used, to know whether you are still there.

It takes and sends pictures after each step, as in the other modes, and when you have
done something else in the same app. It does not take any while the guide is paused, or
while you are in another app, unless the step itself has led you there. A click on the
taskbar does that, for example. What you click and type in the other app never counts
as the step. If you press **I did it**, **Go on here**, **I have done it** or **I need
help**, or ask something while you are there, Sky-Dev looks at that app.

Nobody can tell for sure why an app has come to the front. If one opens by itself within
20 seconds after a step, and you have done nothing else since, Sky-Dev takes it for what
the step has opened, and looks at it. That can be a call that comes in at that moment.

Press **Pause** before you do something that is none of its business in the same app.
It then also stops speaking and closes the microphone. **Play** or the talk shortcut
go on.

If Sky-Dev asks for a password or a code, there is no place in the bar to type it. You
enter it in the app, and the model only hears that you have.

What you type into a field is on the screen afterwards, and so in the next picture,
unless it is one of the fields above.

After an answer, the drawings stay until your next click or key, for two minutes at
most. Until then Sky-Dev notices clicks and keys, and asks where the marked controls
are. It takes no pictures.

Pictures are kept in memory until the task ends. They are only saved if you turn that on:
see below.

## When it listens

The one Allow covers the microphone. You can take that part back by itself in the
settings. Sky-Dev does not listen until you have allowed it and have chosen what
turns speech into text: this computer, or the Transcriber model of a provider. After
that the microphone is open:

- when the bar opens or you press its microphone button, until you have made a
  request or nobody has spoken for 20 seconds
- while a task runs, to hear "stop", "pause" and "continue", and in a guide also
  "next", "again" and "help". Not after you have pressed **Pause**, until you press
  **Play**. After you have said "pause", it stays open to hear "continue"
- while you hold the talk shortcut

The bar shows when Sky-Dev listens, and its microphone button turns listening
off. The first two can be switched off in the settings. Your system's own switch
for the microphone still counts: a Mac asks you the first time, and Windows has
it under Privacy in its settings.

While the microphone is open, Sky-Dev measures on this computer how loud the
sound is, and nothing else. Sound that is no louder than the room is dropped
here and goes nowhere. So is anything shorter than a word. Each longer stretch
that is louder, up to 30 seconds, is turned into text:

- **On this computer**, if you downloaded a speech model and use it. The sound then
  never leaves this computer. That is so for every sound, also while a task runs.
- **By the provider** of your Transcriber model, if you chose one instead. Sky-Dev
  sends it the recording, and it sends back the words.

If you change from one to the other, an open microphone closes first. What you were
saying at that moment is dropped.

Sky-Dev cannot tell speech from other loud sound, or your voice from another
one. So a provider also gets what people near you say, and what a video says,
while the microphone is open.

A recording is held in memory until there is text, or an error. It is never saved.
The words are shown in the bar when Sky-Dev did not simply do what they said.
A request you say is then handled like one you type, whoever turned it into text:
it goes to your Planner and Decider, and is part of the history if you keep one. A command that happens at once, such as "scroll down", is not sent
to your Planner. If the safety rules do not cover it, your Decider gets it.

If more than 12 stretches of sound come within a minute, Sky-Dev stops listening
and says so. That is a room full of sound, not requests.

## When it speaks

If you asked aloud, Sky-Dev says its answers and questions aloud. It uses the voice
of your system, which works without internet and sends nothing anywhere. People
near you can hear it: an answer may contain what is on your screen. You can turn
this off in the settings.

The microphone picks this voice up as well. Whatever is heard while Sky-Dev speaks,
and for 0.7 seconds after that, is dropped on this computer.

## On the Models page

Sky-Dev contacts the providers you connect when you press a button:

- **Paste key, Connect, Test connection** and choosing a model ask for the list
  of models. OpenRouter is also asked whether the key is valid.
- **Test model** sends a small made-up picture or question. For a Transcriber it
  sends one second of a tone that Sky-Dev makes itself. The microphone is not
  used. Your provider charges for it, usually less than a cent.

**Download** gets a speech model from `huggingface.co`, which passes the request on
to a server of its own, under `hf.co`. They learn your internet address, the name of
the model and the version of Sky-Dev. Nothing else is sent, and nobody is asked
again after that. The model is a file on this computer, in a folder called
`speech-models`. That is in `%LOCALAPPDATA%\com.aiwithrakshi.Sky-Dev` on Windows and
in `~/Library/Application Support/com.aiwithrakshi.Sky-Dev` on a Mac. **Delete**
removes it. **Test** in that list sends nothing.

## On this computer

Windows can keep a history of the clipboard. If yours is on, delete the key there
after pasting it (Windows+V).

Your choices, token counts and the history are kept in a file on this computer. Keys are
not in it: they are in your computer's password store.

**The history** holds what you asked, the steps, how it ended and what it cost, for the
last 500 tasks. A step can hold what was typed, such as a letter. Passwords and codes
are not in it, because Sky-Dev never gets them. You can turn the history off on its page.
Then the Usage page has only numbers. **Delete the history** takes all of it away, and
overwrites it in the file. What was spent stays, without a name, because the budget needs
it.

**Pictures of tasks** are only kept if you turn that on under History. They are exactly
what the model got, for the last 20 tasks, in a folder on this computer. They are
deleted together with the history.

**Your instructions** go to the provider of your Planner model with every task.

Outside a task, Sky-Dev takes a picture of your screen only when you press a button
in Doctor. It shows it to you and keeps it in memory until you close the page.
Doctor's microphone check opens the microphone for three seconds when you press
its button, and says how loud it was. It keeps and sends nothing.

It writes a local log with its version, your operating system, the result of each
check, how long each step took and any errors. For speech it notes how long it
was and what kind of thing Sky-Dev did about it, and for a guide, that you went to
another app and came back. It holds neither your screen nor what you typed or said, nor
the names of windows, of apps or of your microphone. Logs are deleted after seven days.

## Looking for new versions

Once a day, Sky-Dev asks GitHub for the newest version. It downloads one small file that is
the same for everybody. GitHub learns your internet address, as with every download, and that
the updater of an app asks. The request says nothing about you, your version or your tasks.
If you press **Update**, the installer is downloaded from the same place.

It also asks one minute after a start, if it knew of a newer version before that is not
installed yet. If GitHub does not answer, it tries again after an hour.

Sky-Dev only does this after you have allowed it to use your computer. You can turn it off
under General. Then it only looks when you press the button.

There is no telemetry.

This page changes with each phase, so that it always describes what the app really
does.
