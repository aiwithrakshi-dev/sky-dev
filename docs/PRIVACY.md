# Privacy

## What goes to whom

| What | Who gets it |
|---|---|
| The sound of what you say | Whoever turns it into text: this computer, or the provider of your Transcriber model |
| What you say or type, as text | The provider of your Planner model. If something is to be done, also the one of your Decider model. If your words answer a question of Sky-Dev, that goes along, with what you had said before it |
| Pictures of your screen | The provider of your Planner model, and only for a task |
| The text of what Sky-Dev says aloud | ElevenLabs, if you use a voice of it. Otherwise nobody |
| The sound in the room while Sky-Dev sleeps | Nobody. This computer looks for its name in it |

Everything goes straight to these providers, never to us. What they keep depends on your
agreement with them.

The first time, Sky-Dev asks once whether it may use the computer, and says what
it sends and to whom. Before you press Allow, it captures, hears and sends nothing by itself.
It does not ask again. If you choose a model from another provider in the settings later,
what it sees goes there instead. You can take the permission back in the settings.

## When you only talk

If there is nothing to do on the computer, Sky-Dev takes no picture and reads no window. The
provider of your Planner model gets:

- what you typed or said, as text
- the last things that you have talked about, with the answers: at most eight, and none
  after ten minutes without a word
- your instructions, the name that you have given Sky-Dev, your language, the day and the time

That model decides whether it has to look at your computer for the answer. If so, a task
begins. If your words clearly ask for something to do, such as "open", "send" or "show me
how", a task begins at once.

## While a task runs

For each step of a task, Sky-Dev sends the provider of your Planner model:

- what you typed or said, as text. With it go the last things that you have talked about,
  your instructions, the name of Sky-Dev and your language
- a picture of every display that changed, made smaller
- the name of the front window and its app, and the names and contents of its
  controls, also of menus that are open. In a crowded window these are the ones that matter
  most for what you want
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
- Sky-Dev itself: the agent, its card and what it draws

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
one was Esc, or one of those that lead to another app, such as Alt and Tab together. While it
turns what you have said into text, thinks about it, or reads the answer out, it only waits for
Esc like this.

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
help**, click the agent, or ask something while you are there, Sky-Dev looks at that app.

Nobody can tell for sure why an app has come to the front. If one opens by itself within
20 seconds after a step, and you have done nothing else since, Sky-Dev takes it for what
the step has opened, and looks at it. That can be a call that comes in at that moment.

Say "pause" before you do something that is none of its business in the same app. It then
also stops speaking. But it goes on listening, or it could not hear "continue". A click on
the agent goes on as well.

If Sky-Dev asks for a password or a code, you cannot type it here: the line is locked. You
enter it in the app, and the model only hears that you have. Do not say it aloud either. The
sound of it would go to whoever turns your speech into text.

What you type into a field is on the screen afterwards, and so in the next picture,
unless it is one of the fields above.

After an answer, the drawings stay until your next click or key, for two minutes at
most. Until then Sky-Dev notices clicks and keys, and asks where the marked controls
are. It takes no pictures.

Pictures are kept in memory until the task ends. They are only saved if you turn that on:
see below.

## When it listens

The one Allow covers the microphone. You can take that part back by itself in the settings,
under Modes & safety. Then Sky-Dev does not listen at all.

| When | What it listens for | Who hears it |
|---|---|---|
| It sleeps | Its name, if you have given it one. Otherwise nothing: the microphone is off | Only this computer |
| It is open | Everything that is said | This computer, or your Transcriber |
| It works on a task, or is paused | Everything as well, to find "stop", "pause" and "continue" in it | This computer, or your Transcriber |
| It has asked you something | Everything that is said, until there is an answer | This computer, or your Transcriber |
| It speaks | Its name, and words such as "stop" | Only this computer |
| You hold the talk shortcut | Everything that is said | This computer, or your Transcriber |

Under Name & voice you can turn off the first (**Open when I say its name**), and under Voice the third (**Keep
listening while Sky-Dev works**). Saving its first name turns the first one on. As long as the
third is on, everything that is said near you during a task is turned into text. What is not
for Sky-Dev is shown on the card for a moment, and that is all. If you turn the third off, it
only listens for its name during a task, and for your answer when it has asked something.

Your system's own switch for the microphone still counts: a Mac asks you the first time, and
Windows has it under Privacy in its settings.

**While it sleeps**, a small model that comes with Sky-Dev looks for the sound of its name. It
runs on this computer and needs no internet. While somebody talks, up to the last 20 seconds
are held in memory and then forgotten. Nothing of that is turned into text, saved or sent.
When the name is found, what was said before it is dropped, and so is the name. What follows
counts, also in the same breath. Your system shows all the time that the microphone is in use.

**While it is open**, it takes everything for something that is said to it: also what people
near you say, and what a video says. Unless you teach it your voice, it cannot tell one voice from another. If a provider turns
your speech into text, it gets all of that. You see that Sky-Dev is open, because the agent is
large and in the middle, unless that would cover something that it has marked for you. If
answers are said aloud, two short notes tell you as well when it
opens and closes. It closes with a click, and by itself after 30 seconds in which nobody
speaks or uses its card. A long answer gets the time to read it on top of that. While you
type, the card stays open for longer, but after 30 quiet seconds the microphone listens for the
name only. A conversation next to it keeps it open.

**While your computer is locked**, or its displays are off, the microphone is off, and Sky-Dev
does not hear its name.

With **Listen only to me**, its name opens it only if this computer does not find that the voice is
surely somebody else's.

It may take something else for its name and open by mistake. Click it then. If that happens
often, choose a longer name.

Sky-Dev measures on this computer how loud the sound is, and a small model that is part of it
says whether it is a voice. Sound that is no louder than the room is dropped here and goes
nowhere. So is what is no voice, such as a fan or a keyboard, what has hardly any speech in it,
and anything shorter than a word. Each longer stretch, up to 30 seconds, is turned into text:

- **On this computer**, if you downloaded a speech model and use it. The sound then
  never leaves this computer. That is so for every sound, also while a task runs.
- **By the provider** of your Transcriber model, if you chose one instead. Sky-Dev
  sends it the recording, and it sends back the words. With ElevenLabs, that begins while you
  are still speaking: Sky-Dev opens a connection when somebody begins to speak, and sends
  sound through it only after this computer has looked whose voice it is. If you use **Save and test** for a
  voice and nothing else turns your speech into text yet, ElevenLabs becomes your Transcriber.
  The same holds if there is a key of ElevenLabs and you have chosen nobody. If you have chosen
  this computer, it stays that way. When it takes more than three seconds, Sky-Dev tells you
  once that ElevenLabs is quicker, and that your voice would go there.

If you change from one to the other, an open microphone closes first. What you were
saying at that moment is dropped.

A recording is held in memory until there is text, or an error. It is never saved. The
words are shown on the card. Something you say is then handled like something you type,
whoever turned it into text. A command that happens at once, such as "scroll down", is not
sent to your Planner. If the safety rules do not cover it, your Decider gets it.

If more than 20 stretches of sound come within a minute, Sky-Dev stops listening
and says so. That is a room full of sound, and no conversation.

## When it speaks

If you asked aloud, Sky-Dev says its answers and questions aloud. People near you can hear it:
an answer may contain what is on your screen. You can turn this off under Name & voice. While your
computer is locked, it says nothing: what a task has found out then is only on its card.

- **With the voice of your computer**, nothing is sent anywhere. It works without internet.
- **With a voice of ElevenLabs**, ElevenLabs gets the text of everything that is said aloud:
  answers, questions, the steps of a guide, and how a task ended. That can hold what is on
  your screen, or the beginning of a letter that Sky-Dev asks you about. What is only shown is
  not sent. Of a long answer, only the beginning is said. Short sentences that were said lately
  stay in memory as sound until Sky-Dev ends, so that they are not sent again.

While Sky-Dev speaks, the microphone picks up its voice as well. So this computer only looks
for its name and a few words such as "stop" meanwhile. Everything else is dropped here, and
so is what is heard right after it, for less than a second. If you turn on **Let me talk over
it**, Sky-Dev takes its own voice out of the sound, and what is left counts as something that
you say. The voice of a Mac is a sound file in your folder for temporary files, until it was
read a moment later.

## What ElevenLabs does with it

If ElevenLabs speaks, it gets the text. If it also listens, it gets the sound of what you say.
Unless you have agreed on something else with it, it keeps both in the USA. Only customers
with a contract for large companies can have it keep nothing, or keep it elsewhere.

It may use both to improve its models until you turn that off in your account there. In
December 2026 the switch was under Terms and privacy, then Data use, and was called "Improve
the models for everyone".

## On the pages Models and Voice

Sky-Dev contacts the providers you connect when you press a button:

- **Paste key, Connect, Test connection** and choosing a model ask for the list
  of models. OpenRouter is also asked whether the key is valid.
- **Test model** sends a small made-up picture or question. For a Transcriber it
  sends one second of a tone that Sky-Dev makes itself. The microphone is not
  used. Your provider charges for it, usually less than a cent.
- **Choose from my voices** asks ElevenLabs for the voices in your account.
- **Save and test** sends ElevenLabs one sentence, with the name that you have given Sky-Dev.
  Then it sends the sound that came back, to see whether ElevenLabs also understands speech.
  The microphone is not used. ElevenLabs charges for both.

**Try it** listens for the name for ten seconds, on this computer only.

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

Your choices, the name of Sky-Dev, token counts and the history are kept in a file on this
computer. Keys are not in it: they are in your computer's password store.

**The history** holds what you asked, the steps, how it ended and what it cost, for the
last 500 tasks. What you only talked about is in it as well, with the answers. It is called
"Talk" there. A step can hold what was typed, such as a letter. Passwords and codes
are not in it, because Sky-Dev never gets them. You can turn the history off on its page.
Then the Usage page has only numbers. **Erase all history** takes all of it away, and
overwrites it in the file. What was spent stays, without a name, because the budget needs
it.

**The memory** holds short sentences that Sky-Dev has learned: about you, if you have said
them yourself, and about how something is done on this computer. They are in the same file.
After a task with four steps or more that has worked, and after you have told it something, it asks the provider of your Planner model
once more what is worth keeping. That request has your words, the steps and the answer in it,
and no picture. What may help goes to the same provider with what you ask later. Passwords,
codes and card numbers are not kept. You see all of it in Settings, under Memory, can take away
each sentence, and can turn it off. Then nothing is learned, and nothing of it is sent.

**Your voice**, if you teach it to Sky-Dev under Name & voice, is kept as a list of 256 numbers in the
same file. The sentences that you read are not kept. Nobody can turn the numbers back into
speech, but they say how you sound. They never leave this computer, and **Forget my voice**
deletes them. What another voice says is then compared here and goes to nobody. That is so
before anything is sent, also with ElevenLabs, which gets your words while you speak. While
Sky-Dev works or waits for your answer, this computer looks by itself for a "stop" in short
sentences of which it cannot say whose they are. If your speech becomes text on this computer
anyway, it reads them. If it cannot tell voices apart at all, nobody is heard without the talk
keys. Somebody who sounds much like you can still be taken for you.

**When it starts**, it listens to nothing before it has read your settings and your voice.

**What it leaves out** is counted for one day: how many sentences, and why. You see that in
Settings, under Voice. What was said is not kept.

**While Sky-Dev is open**, it remembers how loud and how you sound since you have called it, so
that it can leave out a television or other people. That is only in memory, and gone when
Sky-Dev goes to sleep.

**What you have just talked about** is also in memory, so that Sky-Dev knows what "and
tomorrow?" means. That is so without a history, too. After ten minutes without a word it is
not used any more, and it is gone when you quit Sky-Dev.

**Pictures of tasks** are only kept if you turn that on under Privacy or History. They are exactly
what the model got, for the last 20 tasks, in a folder on this computer. They are
deleted together with the history.

**Your instructions** go to the provider of your Planner model with everything you ask.

Outside a task, Sky-Dev takes a picture of your screen only when you press a button
in Doctor. It shows it to you and keeps it in memory until you close the page.
Doctor's microphone check opens the microphone for three seconds when you press
its button, and says how loud it was. It keeps and sends nothing.

It writes a local log with its version, your operating system, the result of each
check, how long each step took and any errors. For speech it notes how long it
was and what kind of thing Sky-Dev did about it, when it heard its name, and when it opened
and closed. For a guide it notes that you went to another app and came back. It holds neither
your screen nor what you typed or said, nor what was answered, nor the names of windows, of
apps, of your microphone or of Sky-Dev itself. Logs are deleted after seven days.

## Looking for new versions

Once a day, Sky-Dev asks GitHub for the newest version. It downloads one small file that is
the same for everybody. GitHub learns your internet address, as with every download, and that
the updater of an app asks. The request says nothing about you, your version or your tasks.
If you press **Update**, the installer is downloaded from the same place.

It also asks one minute after a start, if it knew of a newer version before that is not
installed yet. If GitHub does not answer, it tries again after an hour.

Sky-Dev only does this after you have allowed it to use your computer. You can turn it off
under About. Then it only looks when you press the button.

There is no telemetry.

This page changes with each phase, so that it always describes what the app really
does.
