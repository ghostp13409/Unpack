/** What changed in each version, in plain words, newest first. The What's new page shows it. */
import pkg from "../../package.json";

export const APP_VERSION: string = pkg.version;

/** localStorage key: the last version whose What's new the owner opened. */
export const SEEN_VERSION_KEY = "unpack.seenVersion";

export interface WhatsNewItem {
  title: string;
  text: string;
}

export interface WhatsNewEntry {
  version: string;
  items: WhatsNewItem[];
}

export const WHATS_NEW: WhatsNewEntry[] = [
  {
    version: "0.11.0",
    items: [
      {
        title: "New tasks start by themselves",
        text: "A new task now opens its session right away, whether you add it, a front desk adds it, or you say yes to a suggestion. If Herdr is not running, it starts as soon as Herdr is. If it cannot start, the task says why and has a Start button. Older tasks that never started have the same button; none of them starts by itself.",
      },
      {
        title: "Long chats stay fast",
        text: "A front desk now opens with its newest messages. Show earlier messages, at the top of the chat, brings back more, and nothing is ever deleted.",
      },
      {
        title: "One card for every message to send",
        text: "When a session writes a message for you, the card shows where it goes, who gets it, the message as it will look, and every file that belongs to it. Open a file or show it in its folder from the card. You can send it, edit it, ask for a change, or send it yourself.",
      },
      {
        title: "Results are easier to read",
        text: "A result still starts with one short paragraph. Under it, always in the same order, are what was done, what is left for you, and the links and files.",
      },
      {
        title: "Explain this",
        text: "Under a question is a small Explain this link. It gives the background, what is really being asked, what each choice leads to, and what Unpack would pick, in everyday words.",
      },
      {
        title: "Message watch",
        text: "Unpack can watch Teams and email and wake a front desk only when something new arrives. It looks more often when things are busy and less when they are quiet. Open Schedules to say yes to the two ready-made ones, or to limit one to certain people or words. Watching is free while nothing is new; reading something new costs about a cent. It runs while Unpack is open.",
      },
      {
        title: "A guide you can watch",
        text: "Next to What's new is a Guide. It plays short walkthroughs of everyday work in a picture of the app, one step at a time, and Try it takes you to the right place.",
      },
      {
        title: "Unpack on a Mac",
        text: "Unpack can now be built for a Mac. Give your Claude the link to the project and ask it to install Unpack; the steps are written for it.",
      },
    ],
  },
  {
    version: "0.10.0",
    items: [
      {
        title: "No more flashing windows",
        text: "Unpack used to make small black windows flash on the screen every few seconds while it talked to Herdr, and sometimes they pulled you out of what you were doing. They are gone. When Herdr is not running, Unpack now waits half a minute before it looks again.",
      },
      {
        title: "Dismiss what you do not need",
        text: "Every card under Needs you has a small x. Press it and the card goes away. If a session was waiting for your answer, it simply gets no answer. When the list has things that are more than a week old, Clear older than a week takes them all off at once. A session that is stuck shows again if it gets stuck a second time.",
      },
      {
        title: "Switch a front desk's Claude account",
        text: "At the top of a front desk, the account name is now a small menu. Pick the other account and the next message goes out on it. It waits until the front desk has finished its answer, and it will not switch while the desk is open in Herdr.",
      },
      {
        title: "Switch a task's Claude account",
        text: "A task page has the same menu for its open session. Unpack closes the session when it is idle, opens it again on the account you picked, and carries the conversation over. Settings, under Claude logins, has a button to move all your idle sessions to one account in one go.",
      },
      {
        title: "Achievements now follow big pieces of work",
        text: "An achievement is a result you can show in a review, and it usually comes from weeks of work, not one task. When a front desk sees a big piece of work start, it asks you on the Achievements page whether to follow it. When the work is finished, it writes the achievement for your yes. Small notes from single sessions are kept quietly as proof and no longer fill the page.",
      },
      {
        title: "Open an achievement to see the detail",
        text: "Each achievement has the problem, what you did, the result and who it helped, with the real numbers where there are any, and plain before-and-after bars. You can edit every part, add links as evidence, and copy one achievement, or all of them, as plain text for your review. The front desk now looks for new ones by itself every ten days, once you say yes to that schedule.",
      },
    ],
  },
  {
    version: "0.9.0",
    items: [
      {
        title: "Schedules",
        text: "A schedule sends a message to a front desk at set times, for example every morning or every hour. Open Schedules on the left (the clock) to see them, turn them on or off, run one now, or add your own. You pick how often, and which front desk gets the message.",
      },
      {
        title: "A front desk offers one when you ask for something regular",
        text: "Say \"check my chat and email every hour\" and the front desk suggests a schedule. A small card asks you. Nothing runs until you say Add.",
      },
      {
        title: "They run while Unpack is open",
        text: "Schedules do not run when Unpack is closed. When you open it again, an hourly schedule starts counting from then, and a daily one that was missed runs once. A message from a schedule is marked \"Scheduled\" in the chat. Each front desk also has a small clock at the top to see its own.",
      },
    ],
  },
  {
    version: "0.8.0",
    items: [
      {
        title: "A short welcome",
        text: "The first time you open Unpack, four quick questions help you set it up: your name, where sessions run, how you work, and whether to bring in your Herdr sessions. Every step can be skipped. Settings has a button to see it again.",
      },
      {
        title: "Choose where sessions run",
        text: "Unpack works with the Herdr desktop app or the Herdr terminal version. It finds out which one you have, and Settings shows what it found, with a Re-check button. You can also pick one yourself.",
      },
      {
        title: "Bring in your Herdr sessions",
        text: "Sessions you already have in Herdr can become tasks. Tick the ones you want, keep their names or let Unpack tidy them, and choose whether to close the old tabs that are idle. Sessions that are still working are left open.",
      },
      {
        title: "How I work notes",
        text: "Tell Unpack where asks reach you, what you run your work with, and anything a front desk should always or never do. Front desks and sessions read it, and a front desk can add a lasting fact for you.",
      },
      {
        title: "More than one Claude login",
        text: "If you use more than one Claude login, add them in Settings under More. When you start a new front desk you pick which login it uses. Most people need none of this.",
      },
      {
        title: "Unpack's own folders",
        text: "Unpack no longer guesses a folder on your computer. Sessions start in the space's folder, your projects folder, or a folder Unpack makes for you. You can change both folders in Settings under More.",
      },
      {
        title: "Install with Claude",
        text: "A new INSTALL page in the project tells a Claude Code session how to check your computer, install what is missing, and set Unpack up for you.",
      },
    ],
  },
  {
    version: "0.7.0",
    items: [
      {
        title: "A Needs you button",
        text: "The bell at the top holds everything that waits for you: questions, results, steps to do, stuck sessions and ideas for new tasks. Press Esc or click outside to close it. When something new arrives while the window is behind another, the taskbar button flashes.",
      },
      {
        title: "Shorter, clearer questions",
        text: "A question is now one or two sentences, with the background under it, answer buttons, and the answer the session would pick marked. There is always a Something else box.",
      },
      {
        title: "Steps for you to do",
        text: "When a task needs you to do something by hand, you get a numbered checklist. Each step can have a command with a Copy button and a link. Tick a step as you go. When the last one is ticked the task is told.",
      },
      {
        title: "Stuck sessions show up",
        text: "When a session waits for a key press in its terminal, it now appears in Needs you and on its task page. You can read what it says, then answer Yes or No, type a reply, or open it in Herdr.",
      },
      {
        title: "Home shows spaces",
        text: "Home is now a few space cards. Each has a dot and one line, like 2 running, 1 needs you, 5 open. Detailed adds what is running and the last update. A space with nothing open is left out in Simple. The old Needs you list on Home is gone; one line opens the button's drawer instead.",
      },
      {
        title: "A page for each space",
        text: "Click a space to see its tasks. The ones that need you come first, then the running ones, then the rest. Tasks on hold or not touched for a week sit under Quiet, and tasks finished in the last day under Done lately. Back goes to Home, and from a task Back comes back to the space.",
      },
      {
        title: "All work",
        text: "One quiet line under the spaces counts everything: active, waiting, on hold, done, not touched for a week. Click it for a list of every task with filters and a search box. Each row has Open, Archive or Bring back, and Hold or Take off hold.",
      },
      {
        title: "Hold and archive",
        text: "Hold a task to park it without finishing it. Finished tasks move to the archive a day later, and you can bring any of them back from All work.",
      },
      {
        title: "Message a task",
        text: "Every task page has a box at the bottom. Type a message, press Enter, and it goes straight to that task.",
      },
      {
        title: "The task page, simpler",
        text: "In Simple the page shows where the task stands, what comes next, what was done, the open question and the results. Detailed is the full page as before. Hold and Archive sit beside Park and Done.",
      },
      {
        title: "A calmer Tasks screen",
        text: "To-dos are grouped by space. A group stays closed unless something in it is running or needs you. Each row shows only the title, a state and the steps count; open a row to see its steps. Done tasks are behind Show done.",
      },
      {
        title: "Front desks list their tasks",
        text: "A front desk shows a small arrow when tasks it handed over need a look. Open it to see them. You can also open a front desk in Herdr and bring it back to the chat here.",
      },
      {
        title: "Sessions stop waiting in the background",
        text: "Sessions no longer keep a waiting program running, so Herdr shows what each session is really doing: working, idle, or stuck in its terminal.",
      },
      {
        title: "More kinds of files, in a panel you can resize",
        text: "Drag the left edge of the file panel to make it wider or narrower. It now shows tables, video, audio, PDFs and whole folders. Buttons open a file in your editor, in its folder, or with the default app. A folder can open in File Explorer, a terminal or Herdr. Folder paths in text are clickable too.",
      },
      {
        title: "Short file names find their file",
        text: "When a session writes a short file name, the app now looks for it in the task's folders instead of saying it is missing.",
      },
      {
        title: "This page",
        text: "What's new sits at the bottom of the side bar. A dot shows on it after an update until you open it.",
      },
    ],
  },
];

/** True when the owner has not opened What's new since this version came. */
export function hasUnseen(seen: string | null, current: string = APP_VERSION): boolean {
  return seen !== current;
}

export function readSeenVersion(): string | null {
  try {
    return localStorage.getItem(SEEN_VERSION_KEY);
  } catch {
    return null;
  }
}

export function writeSeenVersion(version: string): void {
  try {
    localStorage.setItem(SEEN_VERSION_KEY, version);
  } catch {
    /* private mode: the dot comes back next run */
  }
}
