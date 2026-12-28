# Changelog

What is new in each version, in words for the people who use Sky-Dev. The part of a
version is also what the app shows when it offers that version.

## 0.16.2

Sky-Dev opens when you call it, and not by itself.

- It had become much too easy to open since version 0.15: ordinary speech, a video or somebody
  else in the room could do it many times an hour. It listens much more closely now.
- A name counts if it is said after a short pause, as when you call somebody. In the middle of a
  sentence it has to be very clear.
- With "Listen only to me", only your voice opens it.
- If the system starts Sky-Dev a second time, the agent does not come up.

## 0.16.1

Sky-Dev is there after a restart.

- It starts by itself when you sign in, and waits for its name in the corner. You can turn that off
  under General, or in the settings of Windows, and it stays off then.
- If it is missing in the list of what Windows starts, for example because another version was
  installed by hand, Sky-Dev puts itself back the next time it runs.
- The icon next to the clock comes first now, and the windows that nobody needs yet come later. If
  Windows is not ready for the icon or a window, it tries again instead of giving up.
- Opening it a second time while it is still starting does not confuse it any more. It had begun to
  listen before it knew your settings and your voice.

## 0.16.0

Sky-Dev only asks about what matters.

- There is a new level under Modes & safety: "Only essentials". Sky-Dev then asks before it pays,
  signs in, shuts down or restarts the computer, switches off a protection, or deletes something
  that nobody can bring back. Everything else runs without a question.
- **If you had "Before sensitive steps", you have "Only essentials" now.** That happens once. You
  can go back under Modes & safety. The two other levels stay as they were.
- It still asks before it sends something or runs a command that you have not asked for, such as
  when a page or a mail wants it.
- Every action is asked about once, and not again when the app wants to know whether you are sure.
- Questions are short: at most twelve words.
- Paying needs your OK at every level, and Sky-Dev never types a password or a code.

It is faster, and costs less.

- With ElevenLabs, your words become text while you are still speaking. If this computer does it
  and takes longer than three seconds, Sky-Dev tells you once that there is a quicker way.
- More commands work at once, without a model, in English, Hindi and Kannada: "ಕ್ರೋಮ್ ತೆರೆ",
  "क्रोम खोलो", "refresh the page", "open a new window", "zoom in" and others.
- A task only carries along the latest picture of your screen and the latest list of controls. In
  our count over five tasks, the model reads 72 percent less.
- It takes several steps at once where it is sure of them, and does not ask a second model about
  steps that can only open something.
- After short tasks, and after those that failed, it does not ask what there is to learn.
- It says short results aloud. Long ones are on the card.
- Fixed: while it learned your voice and nothing turned speech into text, it tried to open the
  microphone thousands of times a second.

It reacts to you, and not to the room.

- "Thank you very much", "ತುಂಬಾ ಧನ್ಯವಾದಗಳು" and "बहुत धन्यवाद" are not taken for a request any more.
  "Thank you, now open Chrome" still opens Chrome.
- A "hello" gets a short hello back, without a model. A second one within a minute gets none.
- With "Listen only to me", nobody else is sent to a provider, also not for a moment. If you want
  to stop a task with your voice and it does not hear you, say "stop, stop", or press Esc twice.
- Noise without clear speech in it is not sent to anybody.
- Settings, Voice shows how many sentences were left out today, and why.

## 0.15.0

Sky-Dev hears you at the first call, answers sooner, and asks less.

- It finds its name in a loud room: with a fan, music or people talking beside you.
- It listens to whoever has called it, and leaves out what comes from the rest of the room.
- Speech becomes text several times faster on your computer, and old noise does not make you wait.
- It only asks before something sensitive: paying, signing in, deleting, sending, or changing what
  protects your computer. You can switch most of these off under Modes & safety.
- The installers have the look of Sky-Dev.
- A click in the menu of the agent is not lost any more when a card comes or goes at the same
  moment.

## 0.14.0

Every screen of the design is in Sky-Dev now.

- The icon next to the clock has a new menu on Windows: how Sky-Dev works, private mode, and what
  today has cost.
- A question shows the app, the window and the exact step in a table, and how much time is left.
- The card tells what is done and what comes next. In the end it says how many steps a task had,
  how long it took and what it cost.
- While Sky-Dev works, a small bar at the bottom of the screen says how, and how to stop it.
- Choose for yourself whether it asks before sending, deleting, closing something or running a
  command. It never pays without your OK, at any level.
- Private mode is one switch, and remembers its app. Your instructions have a switch as well, and
  notes can be changed.
- Sky-Dev can stay in the corner while it talks with you.
- The history shows how long each task took. Providers show when they were tested, and how fast
  they answered.

## 0.13.0

Sky-Dev has a new look.

- Everything has a new design, for light and dark screens. You choose one under General, or
  leave it to your system.
- The first time, Sky-Dev leads you through the first steps: what it sees, your AI model, its
  name, and your voice. You can go through them again under General.
- The round agent has turning lights, and a sign for each thing that it does. While it works, a
  kingfisher flies in its card.
- Choose your microphone, and how fast Sky-Dev speaks.
- Write notes that count in one app only, such as "Show me the draft first" for Gmail.
- See what the last seven days have cost, by provider and by day. Save the history or the
  usage as a table.
- Search your history, and let old tasks go by themselves.

## 0.12.0

Sky-Dev listens to you, and not to the room.

- Teach it your voice: read three sentences under Voice in the settings. After that, a
  television, music with singing or other people are not taken for you any more, and what they
  say is not sent anywhere.
- Your voice stays on your computer, and you can make Sky-Dev forget it.

## 0.11.0

Sky-Dev learns, and does not forget it.

- It remembers what will help next time: names, how you like things done, and what worked on
  your computer. Tell it "remember that…" or "forget that…", or let it learn from your tasks.
- The new page Memory in the settings shows all of it. You can take away each thing, or turn
  it off. It stays on your computer.
- A task with a model of Anthropic no longer ends with an error as soon as one step fails.

## 0.10.0

Now you talk with Sky-Dev as you would with a person.

- A round agent has taken the place of the bar. It sleeps in the corner of your screen,
  and comes to the middle when you talk with it.
- Give it a name, such as "Hey Jarvis". It opens when you say that, and closes when you
  say "bye". It listens for its name on your computer only.
- Ask it anything. If there is nothing to do on the computer, it simply answers. It
  remembers what you have just talked about.
- With a key of ElevenLabs, it speaks with a voice that you choose. If nothing turns what
  you say into text yet, ElevenLabs does that too.
- Choose one language: English, Hindi or Kannada. It hears, thinks and speaks in that one
  only.
- There are hardly any buttons left. A click on the agent does what makes sense at that
  moment. A right click opens a menu, where you can also type.
- What it does with a task is now in the settings, under General: Control, Guide,
  Background or Preview.
- Some steps you can allow with your voice: say "yes" and the two digits on the screen.
  Deleting, paying and signing in still need a click.

To begin, open the settings and look at the new page Voice.

## 0.9.0

The first version that keeps itself up to date.

- Sky-Dev looks for a newer version once a day and offers it. It never updates by
  itself, and you can turn the daily look off.
- There is an installer for PCs with an ARM processor, and one for companies (MSI).
- If you remove Sky-Dev on Windows and choose to delete its data, your keys are
  deleted as well.
- All open-source licences are in the app: Settings, General, Open-source licences.
