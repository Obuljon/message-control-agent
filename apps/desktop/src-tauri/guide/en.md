# WALL-E user guide (English)

<!-- Used by the Assistant chat (ADR-0043). One section per topic: the line
"## <id>: <title>" starts it. Keep sections short and use the exact button and
page names of the app. Every command written here must exist. -->

## start: Getting started
WALL-E runs on your computer and helps with your Telegram messages, tasks and AI replies. First steps:
1. Accounts page: press "Connect Telegram" and sign in.
2. AI Models page: press "Add AI connection" and add a key (free keys exist, for example Groq or Google Gemini).
3. Chats page: open a chat and choose "AI in this chat": Off, Suggest or Auto.
4. Assistant page: write what you need in your own words, or type / to see commands.
/status shows what is running now; /help lists all commands.

## telegram: Connecting Telegram accounts
1. Open Accounts and press "Connect Telegram".
2. Choose "Scan QR code" (recommended): on your phone open Telegram → Settings → Devices → Link Desktop Device and scan the code.
3. Or choose "Phone number": pick the country code, enter the number, then the code Telegram sends and press "Verify code". If you use two-step verification, enter that password and press "Verify password".
4. Another account: in "Telegram accounts" type a name in "Label for another account", press "Add account", then connect it the same way.
"Remove" next to an account signs it out of WALL-E. Codes and passwords are typed only in this protected form, never in the Assistant chat.

## max: Connecting a MAX bot
MAX works through its official Bot API, so WALL-E connects a bot, not a personal account.
1. Create a bot in MAX and copy its token.
2. Accounts page → "MAX Bot API": enter an "Account identifier" (any name, for example max-default) and the "Bot token".
3. Press "Save and test". The token goes to the system keyring and is never shown again.
"Remove stored credential" disconnects the bot. Viber is listed on the Accounts page but is not available in this build.

## chats: Reading and sending messages
1. Open Chats. Choose the account at the top (round letters), then a chat on the left; "Search chats" finds a chat by name.
2. Write in the box at the bottom and press Send. To answer a specific message, press "Reply" on it.
3. Photos open with a click, voice messages play in place, documents are saved with "Save document".
From the Assistant you can also send one message: say it in your own words ("write to Aziz that the meeting moved to 15:00"; the assistant writes the text) or type it exactly with /send @name "text". You always see the text first; after you confirm it is held 10 s with Cancel, then sent at once.

## chat_ai: AI in a chat (Off, Suggest, Auto)
Each chat has "AI in this chat":
- Off: AI does nothing in this chat.
- Suggest: press "Suggest AI reply"; AI reads the last 30 messages and shows a draft you can Edit, Send or Reject.
- Auto: AI replies for you after a quiet pause. It also needs "Reply automatically in chats set to Auto" on the AI Models page and automation not paused.
In groups, Auto works only in groups you own or administer, and only for messages that mention you or reply to you.
From the Assistant: /auto <chat> off|suggest|auto, for example /auto Aziz suggest.

## ai_connections: AI connections and keys
1. AI Models page → "Add AI connection" → "Choose a provider".
2. Paste the "API key" (it goes to the system keyring), press "Load models", pick a model, save.
3. Press "Test" to check it. "Move up"/"Move down" change the order; "Parallel requests" sets how many requests a key answers at once (keep 1 for free keys).
All enabled connections work together; when one hits its limit, the next one answers.
Keys are entered only in this form, never in the chat. From the Assistant: /ai (list), /ai test <name>, /ai on|off <name>, /ai up|down <name>, /ai capacity <name> <1-8>.

## auto_replies: Automatic replies on your behalf
On the AI Models page, under "Transparency" and "Automatic replies on my behalf":
1. Turn on "Allow AI to read messages of chats I choose" (the main switch).
2. Turn on "Reply automatically in chats set to Auto".
3. "Wait before replying (seconds)": WALL-E waits this long after the last message; if you answer yourself, AI stays silent.
4. Optional: "Also reply to everyone in one-to-one chats whose mode you never chose", the "WALL-E:" marker, and "Extra instructions for the AI" (how you write; press "Save instructions").
Every automatic reply appears under the bell at the top. From the Assistant: /auto replies on|off, /auto everyone on|off, /settings delay <seconds>, /settings marker on|off.
If AI does not reply: the chat must be set to Auto, both switches above must be on, automation must not be paused (/status shows it), and an AI connection must work ("Test" on the AI Models page). In groups AI answers only messages that mention you or reply to you.

## decisions: Asking you when a decision is needed
When a person asks for something only you can decide (a meeting, money, a promise), AI can ask you first instead of guessing.
1. AI Models page → "Ask me when a decision is needed".
2. Set where to ask you: me (your Saved Messages) or another @username of yours.
3. Optional: a message the person gets while waiting, and when to remind you.
You answer in Telegram with the option number (or reply to the question); AI then answers the person according to your decision.

## knowledge: Your answer list and "About me"
Both are used only by automatic replies.
- "Answer list" (AI Models page): your standard answers to frequent questions (prices, address, hours). AI keeps their facts exactly. From the Assistant: /answers, /answers add question = answer, /answers remove <number>.
- "About me": a longer text about you (what you do, how to reach you), up to 8,000 characters. Do not put passwords or private data in it: it is sent to the AI provider with each automatic reply.

## notes: Notes about people and short names
A note tells the AI who a person is and how to talk to them (for example: classmate, informal, likes football).
1. Chats page: open the chat, write in "About this person (for AI)" and press "Save note". "Draft with AI" suggests a note from the history.
2. Or in the Assistant: /note Aziz (show), /note Aziz + text (add), /note Aziz = text (replace), /note Aziz - (delete), /note Aziz draft.
Short names: /alias boss = @Sardor, then write "boss" instead of the name. Notes are kept in encrypted storage and sent to the AI only with that person's replies.

## tasks: Scheduled tasks
Tasks page has three tabs: the task list, "Check-ins" and "Conversation tasks".
1. Easiest: tell the Assistant what should happen and when, for example: "every working day at 9:00 remind the sales group to send the report". The form fills in; check the "Final report" and press Create.
2. Or on the Tasks page press "Create a task": choose the "Action" (desktop notification, assignment and reminders, conversation with a person), the "Schedule" (one-time, daily, weekly, recurring interval) and save.
From the Assistant: /task <description>, /tasks (list), /tasks on|off|run|delete <number or name>, /report (results). The Workflows page is not ready yet.

## check_ins: Assignments with reminders
An assignment sends work to people, checks later who answered, reminds only those who did not and reports to you.
- Send to: a group (one post mentioning people; you must be its owner or admin) or each person directly. "Everyone except the owner, admins and bots" picks the whole group.
- Fields: the work, optional exact message, "Check after (minutes)", "Reminders" (0-3), time between reminders, "Report after (hours)".
Results are on Tasks → "Check-ins": "Remind now", "Close and report", Delete. Example for the Assistant: /task every day at 9:00 ask the design group for their progress.

## conversations: Conversation with one person (AI)
The AI writes to one person about your topic, answers their replies and reports the result.
- Fields: the person (a one-to-one chat), "Topic and goal", optional first message, "AI messages at most" (1-30), "Ends after (hours)", "Follow-up after silence (hours)".
- If the person asks something only you can answer, the task waits for you: answer in Telegram, then press Resume.
See them on Tasks → "Conversation tasks". From the Assistant: /mission ask Aziz when the website design will be ready.

## assistant: Using the Assistant chat
- Write in your own words; the assistant answers questions and fills in task forms. Nothing is created or sent until you confirm.
- Commands start with /: typing / opens the list. Typing @ opens the people picker.
- "Attach an Excel or Word file" to create tasks from a list; "Download template" gives the Excel format.
- "History" shows commands run from the chat in the last 30 days.
- A shortcut (for example Ctrl+Space) opens the assistant from any program: set it on the Settings page or with /settings shortcut Ctrl+Space.
- Without an AI connection, commands still work.

## safety: Pause and emergency stop
- /pause (Pause) stops new automatic replies and task runs; /resume continues. Both are also on the Automation page.
- /stop is the emergency stop: it blocks all new automation at once, even if AI is busy. It stays on until you press "Reset emergency stop" on the Settings page.
- The tray icon menu has "Pause automation", "Resume automation" and "Emergency stop" too, and "Open Assistant".

## settings: Settings and appearance
Settings page:
- "Theme" and "Interface language".
- "Start with my user session" (start with the computer), "Close the window to tray" (keep working in the background), "Show status notifications".
- "Shortcut that opens the assistant".
- "Emergency controls": reset the emergency stop.
From the Assistant: /settings (show), /settings theme dark|light|mint, /settings language uz|ru|en, /settings autostart on|off, /settings tray on|off, /settings notifications on|off.

## status: Status, activity and history
- /status: automation state, AI connections (busy or resting), open check-ins and who has not answered.
- Overview page: summary of accounts and tasks.
- Activity page: runtime health and the event history.
- Assistant → "History": commands from the chat.
- The bell at the top lists automatic replies and notifications.

## privacy: Where your data goes
- Everything runs on your computer; there is no WALL-E server.
- Telegram sessions, keys and tokens are in the system keyring; messages and notes are in an encrypted database.
- Text goes to your AI provider only when you allow it: chats you set to Suggest or Auto, your answer list, "About me" and notes with automatic replies, and what you write in the Assistant.
- Never type passwords, codes or API keys in the Assistant chat; WALL-E blocks text that looks like a key.
