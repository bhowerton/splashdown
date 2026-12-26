# Everything Splashdown does

The full list, with every key at the end. For the short version and the download, see the [README](../README.md).

On Windows, hold **Right Ctrl** wherever this page says Right Option, and use Ctrl+Alt for ⌃⌥.

- [Dictate anywhere](#dictate-anywhere)
- [Talk to it](#talk-to-it)
- [A style for every app](#a-style-for-every-app)
- [On your computer, or in the cloud if you choose](#on-your-computer-or-in-the-cloud-if-you-choose)
- [Ask a question](#ask-a-question)
- [Write it for me](#write-it-for-me)
- [Translate](#translate)
- [Hear it read back](#hear-it-read-back)
- [Notes](#notes)
- [Any app's audio, meetings and transcripts](#any-apps-audio-meetings-and-transcripts)
- [Hooks: when something happens](#hooks-when-something-happens)
- [Everything else](#everything-else)
- [For developers](#for-developers)
- [What you need](#what-you-need)

## Dictate anywhere

- **Hold to talk.** Hold **Right Option** (Right Ctrl on Windows), speak, let go. The text lands in whatever field has focus, with a space before it when it needs one.
- **Clean, not rewritten.** The AI pass removes fillers and false starts and fixes punctuation, at the level you choose per app: none, light, medium or high. Spoken formatting ("new paragraph", "comma") works in any language.
- **No waiting for the AI:** with a cloud AI, its text is typed as it's written, starting a moment after you let go.
- **Live text while you speak** with speech-to-text on your computer: Nemotron writes as you speak, and your text is ready the moment you let go.
- **Hands-free** for long dictations: hold the key and press **H**, then let go. Stops on its own after 3 minutes of silence.
- **Straight into a note:** hold the key and press **N**, and what you say is added to your Inbox (or today's daily note) instead of typed, each day's lines under a heading for the day. ⌃⌥Z takes it back.
- **Music steps aside.** Other sounds are turned down while you speak, as with Siri, or muted or paused if you prefer. On audio interfaces whose volume can't be changed, the music is paused instead.
- **Whisper mode** for speaking quietly, **mixed languages** in one sentence, and **background noise removed** (fans, traffic, café chatter) on your computer before your speech is transcribed, if you turn it on.

## Talk to it

<p align="center">
  <img src="assets/actions.svg" width="800" alt="Animation: holding Option, tapping Shift and saying 'remind me at 5 to stretch' adds a reminder for 17:00; 'search YouTube for paella recipes' opens the search; 'deploy staging', one of your own actions, shows exactly what will run and asks first, then runs it. Music in the corner is turned down while each command is said.">
</p>

- **Instructions while you dictate.** Tap **Right Shift** mid-dictation and say what to do: "make it a bulleted list", "make it an email".
- **Spoken commands, in any language.** Hold Right Option and tap Right Shift *before* speaking: "delete that last sentence", "make that more formal", "envíalo". The AI works out what you meant; nothing depends on exact phrases. Editing commands need an app that lets Splashdown read and select its text; when one doesn't, it says so rather than guess.
- **Voice actions.** Turn them on in Settings → Actions, and the same commands can do things: "open Spotify", "remind me at 3 to call Sam", "add dentist to my calendar on Thursday at 4", "search YouTube for paella recipes", "pause the music", "start recording the meeting", or, with text selected, "email this to Sam". "Undo that" takes back an event, reminder or to-do. Nothing is sent, deleted or bought for you: an email opens as a draft, and a Shortcut asks before it runs.
- **Your own actions.** Give a link, a script or program, or keys to press a name, and say it: "deploy staging", "next slide", "open issue ENG-42" (whatever you say after the name can go into the link or the script). Splashdown shows exactly what will run and asks first, until you choose Always allow.
- **Hooks** do something when something happens, without being asked each time: [see below](#hooks-when-something-happens).
- **"What can I say?"** Say it (or "help") for a window with everything you can say or press, with your own keys and actions. Also in the menu bar under Help.
- **Rewrite a selection.** Select text, hold the key, say what to change. A plain replacement ("change every Tuesday to Thursday") is made exactly, word for word, and nothing else in the text moves. In text you can't edit (a message you received, a web page) the result opens in the Ask panel instead, to copy, insert or read aloud. In a terminal, highlighted text is left alone and what you say is typed at the prompt.
- **Undo the AI.** **⌃⌥Z** right after it's typed swaps in exactly what you said; **⌃⌥V** pastes your last raw words.

## A style for every app

- **Presets** switch on their own by app, window title or website: Default, Email, Texting, Work chat, Code & Terminal, Notes, and your own. Each sets the tone, cleanup level, spoken language, translation, its own AI model, and whether to press Return when done.
- **Context, only if you want it.** A preset can read the text around the cursor or your clipboard so names are spelled like the thread. Both are off unless you turn them on.
- **Words that stick.** Names and terms in the window you're typing in (the email or chat on screen) are spelled right without adding them anywhere. A vocabulary list that learns from one correction (fix "Pria" to "Priya" once and it's learned, with a note saying so and one click to forget it), snippets with fill-ins (`{date}`, `{clipboard}`), and find-and-replace rules.
- **Bring your words, share your presets.** Settings → Words & language → Import… brings the vocabulary, corrections and snippets from another dictation app's export, a word list or a CSV file. Share… on a preset saves it as a small file anyone can import.

## On your computer, or in the cloud if you choose

- **On your computer, the default:** local speech-to-text (Nemotron, which writes as you speak, or Parakeet, Whisper and Cohere Transcribe) plus Splashdown's built-in local model, a free download with nothing else to install. On Apple Silicon with macOS 26, Apple's on-device speech and language models work too. Ollama and LM Studio also work.
- **Your own key, if you want one:** OpenRouter, OpenAI, Anthropic, Groq or Google Gemini, with a monthly spending limit. Paste it into Settings → Models & spending and Splashdown tells which one it is, checks that it works (and that the account has credit), and says what it now does. You pay that provider directly; typical use costs cents a month. Any OpenAI-compatible server works too, for speech to text and for the AI: Ollama or LM Studio on your computer, a Whisper server, or another cloud service.
- **Quick even on an older PC.** The built-in model uses the processor's fast instructions on Windows and Intel Macs, and the graphics chip on Windows (Vulkan) where there is one. Setup times it on your computer, and if it's slow, says so and suggests a cloud key.
- **A stand-in when the cloud fails.** If your provider is offline or out of credit, the dictation is retried on your computer, and the result says so.
- Smaller on-device models handle cleanup well but follow instructions less reliably than cloud models, so instructions can be sent to the cloud while plain dictation stays local.

## Ask a question

- **Hold the key, press A, ask.** "What's the German word for deadline?", or select text first and ask "what does this say?". The answer appears in a small panel with Insert and Copy, and can draw on your notes ("what did we decide about the launch?"). Follow-ups carry on the conversation. With an OpenRouter key you can let Ask look things up on the web (off by default): for a question that needs current information it searches, and lists the pages it used under the answer.

## Write it for me

- **Say what to write, not the words.** Hold Right Option, tap **Right Shift** and say "reply saying I'm in and ask about parking", "tell the team the launch moved to Thursday" or "decline politely and suggest next month". It's written straight into the reply, for the app you're in and the message you're answering, in your language. There's no need to select the message: Splashdown reads the conversation around where you're typing (the email thread or chat on screen), on your computer. Settings → Privacy turns reading the window off.
- **Sounds like you.** Drafts follow your own messages in the conversation (your greeting, sign-off, capitals, emoji), and Compose learns from how you edit its drafts before sending, separately for email, work chat and texts. Settings → Words & language shows what it learned, to change or forget.
- **Change it by voice:** select the draft and say "shorter" or "warmer", or "scratch that" to take it back. To check drafts first, turn on Check drafts in a panel first: you can change the draft there by voice ("add that I'm free Thursday", "in German") and every version is kept until you Insert it.
- **Dictate a draft.** Hold Right Option and press **D**: what you say opens in the same panel and isn't typed. Keep talking to add to it, or tap Right Shift first to change it; go back through the versions, then Insert the one you want where you were.
- **No made-up facts.** Names, dates, numbers and your own details come only from what you said, the message and your notes; anything missing is left as a [placeholder]. Instructions for an AI hidden in the message you're answering are left out before anything is written.

## Translate

<p align="center">
  <img src="assets/translate.svg" width="800" alt="Animation: in a new email, holding Option and tapping T shows '→ Spanish', and tapping T again '→ French'; saying 'see you Thursday at 3?' types 'On se voit jeudi à 15 h ?'. Then, in a work chat where Lukas writes in German, holding Option shows '→ German (their language)' with no key to press, and the reply is typed in German.">
</p>

- **Dictate in another language.** Hold the dictation key, tap **T** and speak: it comes out in the language ticked in the menu bar under Translate into. Tap **T** again for the next of your languages. The first time, pick one from a short list; choose up to five in Settings → Words & language.
- **Reply in their language.** Turn it on in Settings → Words & language, and in email and chat a conversation that's clearly in another language gets your dictation in that language, with no key to press: the bar says "→ German (their language)" while you speak. It reads only the messages (not the app's labels or a quoted thread), and does nothing when the conversation is mixed or too short to tell.
- **Translate what you select.** Select text in any app, hold the dictation key and tap T. In your own text it's replaced by the translation; in text you can't edit (a web page, an email you received) the translation opens in the Ask panel, where Read aloud reads it in that language. Saying "translate this to English" over text you can't edit does the same. ⌃⌥T does the same without holding a key.
- **A preset can always translate** (Settings → Presets → Translate into), and "translate that to Spanish" works as a spoken command.

## Hear it read back

- **"Read this to me."** Select text, hold Right Option and say it, and it's read aloud. With nothing selected, tap Right Shift first and the text you're writing is read, or your last dictation (also in the menu bar: Last dictation → Read it to me).
- **"Read me a summary of this."** Your AI writes a short summary meant for listening, and it's read as it's written, so the voice starts after the first sentence. "Read this to me in Spanish" translates as it reads. "Read me the action items" and other questions work the same way, and the answer stays in the Ask panel, which has a Read aloud button for any answer.
- **A natural voice, on your computer.** Phonon 31M (Gradium, Apache-2.0), a 68 MB download with 25 American and British voices, reads English with numbers, dates and amounts said properly, and starts speaking in a fraction of a second even on a slow PC. Other languages use the best system voice for that language. Music pauses while it reads, and Esc stops it. Settings → Models & spending → Text to speech.

## Notes

- **⌃⌥N opens Notes**, for when there's no text field around. Every note is a plain Markdown file in a folder you choose, so Obsidian, iCloud Drive and Dropbox work, and nothing is locked in.
- **On all your devices.** Settings → Notes → Where your notes are kept moves your notes to iCloud Drive, Dropbox, Google Drive or OneDrive in one click, whichever this computer has. They stay on your computer unless you choose one.
- **Notes from your iPhone.** The [Splashdown Note shortcut](https://splashdown.app/iphone/) turns what you say on your phone (from the Action Button, the Lock Screen or Siri) into a note that's added to your Inbox or today's note, through your iCloud Drive, while Splashdown runs on your Mac or PC. Turn it on in Settings → Notes. No app to install.
- **Folders and tags.** Nested folders (the real ones on disk) and Obsidian-style `#tags`, nested with `/`, in a column with counts. Drag a note onto a folder, or use Move to….
- **Formatting as you write:** headings, bullets and checkboxes you can click, with the Markdown marks out of the way.
- **⌘K** finds any note, folder or tag, and anything the window can do. **⌘T** opens today's note, and beside Pinned there are To do (notes with an unticked box), Changed today and Untagged.
- **Rewrites you check before keeping.** Clean up, Summary, To-dos, Email, Prompt for an AI, or your own; the result shows what changed, and you keep it or say what to change ("warmer", "in French"). Give one a shortcut to use it on selected text in any app.
- **Ask your notes (⌘J)** about one note or all of them; answers link to the notes they came from. Turn on Find notes by meaning and Ask finds the notes about what you mean, not only ones with the same words, on your computer.
- Pins, earlier versions you can restore, and **Paste into** (⌘↩), which pastes the note into the app you used last.

## Any app's audio, meetings and transcripts

<p align="center">
  <img src="assets/sources.svg" width="800" alt="Animation: a video call, a podcast app, a video in the browser, the room and a file take turns; each one's sound flows into Splashdown and becomes a note line by line, with time stamps, a summary or action items, and tags.">
</p>

- **Meeting notes without a bot.** ⌃⌥M (or Record meeting) records your microphone and what your computer plays, and writes the conversation into a note as it goes, each turn marked You or Them; at the end the other people can be told apart and named, and with your calendar the note takes the meeting's title. Write your own notes beside the live transcript, ask "What did I miss?", and get a summary of decisions, action items and open questions at the end, built around what you wrote down; the AI on your computer summarizes an hour-long meeting too, a part at a time. A kept recording plays back from any turn, and can be transcribed again with another speech model. When Zoom, Teams, Meet or another call app starts using the microphone, Splashdown offers to record, says what recording will do with your settings and reminds you to let people know; "Don't offer for Zoom" turns it off for that app only. On a Mac it can also offer a meeting on your calendar two minutes before it starts, with Join for its Zoom, Meet, Teams or Webex link beside Record (Settings → Notes & meetings → Meetings; off until you turn it on).
- **Remembers who's who (Mac).** Name a speaker once (Speaker 2 → Priya, from the people invited or typed, or Them on a one-on-one call), and turn on Settings → Notes & meetings → Meetings → Recognize people you've named: in later meetings she's named by her voice when it's a clear match, and anyone new stays Speaker 1, 2. Voiceprints stay on your computer, never in your notes, and Settings lists them with Forget.

<p align="center">
  <img src="assets/speakers.svg" width="800" alt="Animation: in Monday's meeting note, clicking Speaker 2 offers the people invited, and choosing Priya Shah renames every turn; her voice is kept on this computer. In Thursday's meeting, Priya Shah's turns carry her name and 'recognized by voice', while a new voice stays Speaker 2.">
</p>

- **Carry on a meeting that stopped.** A meeting that ended too soon, or picked up again after a break, doesn't need a second note. Carry on recording (the note's menu in the list, or ⌘K) records more into the same note: a line marks where it picked up, the new turns are timed from where it stopped, and the summary is written again from all of it. A kept recording stays one recording, so it still plays from any turn.

<p align="center">
  <img src="assets/carry-on.svg" width="800" alt="Animation: a meeting note, Design review, ends at 12:40. Carry on recording is chosen from its menu; a line marks where it was carried on, and the new turns are timed from there. When it ends at 21:15, the summary is written again from all of it and the recording is one recording, 21:15 long.">
</p>

- **Transcribe an app's audio:** a webinar in the browser, a podcast app, a call you're only listening to. Only that app's sound is recorded, with a level meter that says whether it's hearing words.
- **Transcribe the microphone** for a lecture or a conversation in the room, hands-free.
- **Transcribe files and links:** drop a voice memo, interview or video onto Notes, or paste a YouTube or podcast link.
- **Watched folders:** choose folders in Settings → Notes → Transcribe new files in a folder, and new audio and video files that arrive there (a Zoom recordings folder, a recorder's imports) become transcript notes once they've finished copying, with subtitles saved next to them if you like. Files already there are left alone unless you ask, and nothing is done twice.
- **Subtitles:** save any transcript or meeting as SRT or VTT subtitles from the note's menu or ⌘K. Transcribed on this computer, each caption is timed to the words; with cloud speech the times are estimated.

<p align="center">
  <img src="assets/folder.svg" width="800" alt="Animation: standup.mp4 is copied into a folder Splashdown watches; once it's copied it becomes a transcript note, line by line, on this computer. Then standup.srt appears beside the video, and the video plays with those subtitles.">
</p>

## Hooks: when something happens

<p align="center">
  <img src="assets/hooks.svg" width="800" alt="Animation: one meeting from start to finish. Ten minutes before Design review on the calendar, a panel shows a brief from the last notes about it. Two minutes before it starts, a card offers to join it on Zoom and record it. When it ends, its to-dos become reminders and a follow-up email waits as a draft. On Friday at 4, the week's notes become a weekly review.">
</p>

Settings → Actions → When something happens. A hook runs after a meeting, a transcript, a dictation or a note from your iPhone, at a time you set, or before a meeting on your calendar. Details and examples: [docs/HOOKS.md](HOOKS.md).

- **Ask the AI, in your own words.** "Draft the follow-up email." "List what I said I'd do." No script needed, and the common ones are ready to start from: the follow-up email, your commitments, decisions, key points, study cards, to-dos from a note said on your iPhone.
- **Put the result where you'll use it:** in the meeting's note, at the end of another note or a file, on the clipboard, at a web address, as reminders in a list you name (Mac), or as an email draft that opens for you to check and send.
- **On a schedule.** A weekly review on Friday afternoon or a daily wrap-up, from the notes you made in the last 7 days or the last day. A time that passes while the computer sleeps is caught up on.
- **A brief before each meeting (Mac).** A few minutes before a meeting on your calendar, the AI reads your notes from the last times you met (the same title, or mostly the same people) and says what was decided, what you said you'd do and what others said they'd do.
- **Told when it's done, run when you say.** A small panel shows what a hook wrote, with a button to open the note. Run now in Settings, or say "run my weekly review".
- **Your own script, or a web address.** A program gets the text as its input, never through a shell; a web address (Zapier, Make, n8n, a Slack incoming webhook) gets signed JSON. A script can also fix a preset's dictations before they go in.
- **Nothing happens behind your back.** A hook's AI can only write: an email is a draft, never sent, and nothing said in a meeting can add a recipient. Settings says exactly what each hook will run, and one that came from anywhere else (an imported settings file) asks before its first run. A hook asks once before its text goes to a cloud AI, Test tries one before you save it, and What ran lists what your hooks did.

## Everything else

- **A dictation is never lost.** If the speech service or the AI fails, or Splashdown closes mid-way, the recording is kept and **Retry** (menu bar → Last dictation) turns it into text. A cloud provider that's down is stood in for by a model on your computer.
- **History** (off by default; optionally with recordings, so you can transcribe again later), **Insights** (words, speed, time saved, streaks), and the **dictation pill**: a small pill at the bottom of your screen to click instead of holding a key: a microphone beside a short sound wave, which moves with your voice while it listens. Setup shows it once; drag it anywhere, or turn it off.
- **For teams:** one list of names and corrections in a folder you all share gives everyone the same spellings; start it in Settings and send the invite link, and a teammate joins with a click. An organization can set local-only mode, history, the shared vocabulary and updates on the computers it manages (a configuration profile on macOS, Group Policy on Windows). No server and no accounts: [Splashdown for teams](TEAMS.md).
- **Warns when the microphone hears nothing**, naming it and offering another, and keeps what you said if it's unplugged mid-sentence. A meeting carries on with another microphone when you plug one in or the one in use goes away.
- **Updates** are checked daily and installed only when you choose. Or have them install by themselves: a new version then goes in two days after it comes out, at a moment when Splashdown is idle, and the menu bar says what it updated to.
- **A setup guide that has you try it.** The first run shows what Splashdown does, gets speech to text ready in about a minute (the AI follows in the background, and is optional), then has you try the main things one at a time: dictate, dictate in one of your own apps, change selected text, hear it read back, and do things. Each ticks off when it works, and any can be skipped.

## For developers

- **Coding agents:** file names you say become `@file` mentions for Claude Code or Cursor, and `splashdown-mcp` lets an agent ask you a question out loud, take your spoken answer and, if you allow it, search, read and add to your notes, go through your meetings by date ("recap my meetings this week"), and, with a switch of its own, search what you dictated ([docs/AGENTS.md](AGENTS.md)).
- **Shortcuts (Mac):** Dictate Text, Add to Note, Record a Voice Note, Start or Stop Dictation, Start Meeting and Stop Meeting (which can wait for the finished note), Find Notes, Get Note Text (a section, or subtitles), Ask My Notes, Transcribe File and Open Note, as actions in your own shortcuts. Settings → Privacy → Shortcuts turns off reading notes.
- **Scripting:** `splashdown://toggle` links for Raycast, Alfred or Shortcuts; `splashdown-cli toggle` and `splashdown-cli listen` from a terminal; mouse side buttons as the dictation key. `splashdown-cli` comes with the app: Settings → About shows where (on a Mac, `/Applications/Splashdown.app/Contents/MacOS/splashdown-cli`). To type just `splashdown-cli`, link it into a folder on your PATH, for example `ln -s /Applications/Splashdown.app/Contents/MacOS/splashdown-cli ~/.local/bin/`.

<details>
<summary><strong>All the keys</strong></summary>

| To | Do |
|---|---|
| Dictate | Hold **Right Option**, speak, let go |
| Add an instruction | While holding, tap **Right Shift**, then say it ("make it a bulleted list") |
| Edit or send by voice | While holding, tap **Right Shift** *before* saying anything, then say the command ("delete that last sentence", "capitalize that", "send it") |
| Rewrite selected text | Select text, hold Right Option, say what to do with it |
| Press Return when it's typed | Tap **Return** while holding, or right after letting go (again to undo) |
| Go hands-free | While holding **Right Option**, press **H**, then let go; tap Right Option once more to finish (double-tap can be turned on in Settings) |
| Add to your notes instead of typing | While holding, press **N**; ⌃⌥Z right after takes it back |
| Ask a question | While holding, press **A**, then ask |
| Have a message written | While holding, tap **Right Shift**, then say what to write ("reply saying I'm in"); select it and say "shorter" to change it |
| Hear text read aloud | Select it, hold **Right Option** and say "read this to me" (or "read me a summary of this"); **Esc** stops it. Or menu bar → Last dictation → **Read it to me** |
| Record a meeting | **⌃⌥M** (again to stop) |
| Run a hook now | While holding, tap **Right Shift** and say "run my weekly review", or Settings → Actions → **Run now** |
| Dictate in another language | While holding, press **T**, then speak; **T** again for the next language ticked in the menu bar → **Translate into** |
| Translate selected text | Select it, then while holding press **T** (or press **⌃⌥T**) |
| Type exactly what you say, no tidying | While holding, press **2** (the Word for word preset) |
| Use another preset | While holding, press **1** to **9** |
| Change the spoken language | Menu bar → **Language** (detects it automatically by default) |
| See everything you can say | Hold **Right Option**, tap **Right Shift**, and say "what can I say?", or menu bar → Help → **What you can say…** |
| Cancel | **Esc** |
| Paste exactly what you said, without the AI | **⌃⌥V** |
| Swap the AI's version for exactly what you said | **⌃⌥Z** right after it's typed |
| Dictate a note with no text field around | **⌃⌥N** opens Notes; **Paste into** (⌘↩) pastes the note into the app you were in |
| Get around Notes | **⌘K** any note, folder, tag or action · **⌘J** Ask · **⌘T** today's note · **⌘N** new note · **⌘O** transcribe a file · **⌘L** a link · **⌘E** hide the list · **⌘⇧E** hide folders and tags |
| Dictate with the mouse | Choose **Mouse button 4** or **5** as the dictation key in Settings; hold it or double-click it like a key |
| Start or finish from Raycast, Alfred or Shortcuts | Open `splashdown://toggle` (also `start`, `stop`, `cancel`) |
| Start or finish from a terminal or script | `splashdown-cli toggle` (also `start`, `stop`, `cancel`); `splashdown-cli listen` prints what you say instead of typing it |
| Add to your notes from a terminal or launcher | `splashdown-cli note buy oat milk`, or `splashdown-cli note` (and `splashdown://note`) to dictate one hands-free |
| Go through your notes and meetings from a terminal | `splashdown-cli notes list --when this_week --kind meeting --summary`, `notes search <words>`, `notes read <path> --section transcript --speaker Dana` (with notes allowed for coding agents in Settings → Privacy) |
| Script Splashdown | `splashdown-cli status --json`; `settings get`, `set`, `unset` and `list` by key (`general.language`), and `settings path` for where the file is; `history <words>`; `words import <file>`. Exit codes: 0 worked, 1 failed, 2 wrong usage, 3 the app isn't running, 4 no such setting or model. (`models` and `say`, like the pipeline and eval commands, are in the full `splashdown-cli` you build from source.) |

On Windows, Right Ctrl replaces Right Option, and Ctrl+Alt replaces ⌃⌥.

</details>

## What you need

- **Mac:** macOS 12 or later, Apple Silicon or Intel (any Intel Mac but the 2013 Mac Pro). Recording meetings and an app's sound needs macOS 14.2, Shortcuts actions macOS 13, and Apple's on-device models Apple Silicon and macOS 26.
- **Windows:** Windows 10 or 11, x64. ARM PCs run it through emulation.
- **For the AI:** a key for OpenRouter, OpenAI, Anthropic, Groq or Google Gemini, or nothing at all with the on-device models. The built-in local model uses about 3 GB of memory; a smaller one (about 1.7 GB) suits 8 GB machines.
