# Discord bug reports and the Bug Hunter leaderboard

Testers report bugs in a Discord **forum** channel (one post = one bug). A bot
copies each post to a GitHub issue and replies with the link, so nothing gets
lost in scrollback. GitHub issues stay the one place bugs are tracked.

What runs, and when (`.github/workflows/discord-bugs.yml`, `scripts/discord-bugs.py`):

| When | What happens |
|---|---|
| Every 15 minutes (started from the maintainer's always-on machine, with GitHub's own timer as a fallback) | New forum posts become GitHub issues, sorted into Bug, Modo gap or Idea (see "Sorting" below). The bot replies in the post with the link and what happens next. Posts tagged **Question** are left alone. |
| With `ANTHROPIC_API_KEY` set | Before filing, Claude sorts the post (see below), tidies it into the bug form's fields, flags likely duplicates (label `possible duplicate`, never closed automatically), and asks the poster for steps when there's too little to go on. The original text is always kept in the issue. |
| A report is opened on GitHub | If someone outside the team opened it (bug or idea form), it's sorted the same way. A bug or a current Modo gap then gets its own forum post, so testers can see it and add "me too". |
| An issue with a forum post closes | The bot says so in the post: fixed (and which commit), duplicate, or closed without a fix. |
| Mondays 15:00 UTC (started from the maintainer's always-on machine in `leaderboard` mode) | The Bug Hunter leaderboard, once switched on (see step 5): a new post each week, named after the day ("Bug Hunter leaderboard: Jan 4, 2027"). The newest one is pinned; older ones stay up as history. Running it again the same day updates that day's post. |

## Sorting: Bug, Modo gap, Idea (feature freeze)

Every report lands in one of three buckets:

| Bucket | Means | Labels | When it's worked on |
|---|---|---|---|
| **Bug** | Broken, crashing, or wrong | `bug` (+ `modelling`, `uv` or `ui` when it's one of those) | Now |
| **Modo gap** | Modo does it and Operandi doesn't, or does it differently | `modo gap` + `modelling`, `uv` or `ui` | Now, if it's modeling tools, UV tools or the UI |
| | | `modo gap` + `post-freeze` | After the polish pass, for any other area |
| **Idea** | Something Modo never did | `enhancement` + `post-freeze` | After the polish pass |

The `post-freeze` label is the "later" list: `is:open label:post-freeze`. When the
freeze ends, set the repo variable `FEATURE_FREEZE` = `off`; from then on nothing
new gets `post-freeze` (remove the label from the old ones when you're ready).

With `ANTHROPIC_API_KEY` set, Claude picks the bucket from what the poster wrote,
whatever tag they chose, and asks them once when it can't tell. Without the key,
the poster's forum tag decides (Idea, Modo gap, otherwise Bug), and a Modo gap's
area isn't known, so it counts as "now". If the bot gets one wrong, just change
the labels on GitHub.

To sort the issues that are already open (once): **Actions > Discord bug reports
> Run workflow**, mode `sort`. Leave "Only print" ticked first to see what it
would change in the run log, then run it again unticked. It only looks at
unassigned `bug` and `enhancement` issues that came from Discord or from people
outside the team, and skips anything already sorted.

**Scoring:** 3 points for each reported bug or Modo gap that gets *fixed*, +1 if the report had steps to reproduce, +1 for a screenshot, video or scene file, and +2 when it's about modeling tools, UV tools or the UI (the freeze's focus; decided by the `modelling`, `uv` or `ui` label the bot or a maintainer sets, not the poster's tag). Duplicates and won't-fix score nothing, so spamming reports earns nothing. A Discord report is credited to the poster's Discord name; a GitHub report to the GitHub login.

Reports from **Help > Report Bug** in the app are filed under the tester's own GitHub account and count by GitHub login. To combine someone's GitHub and Discord reports in one row, add an entry to `.github/bug-hunters.json`. List each account under one person. If you omit `name`, the board uses the display name from the first report it scores for that person. To find a Discord user ID, turn on **Developer Mode**, right-click the user, and select **Copy User ID**.

```json
[
  {"name": "Example Tester", "github": ["example-login"], "discord": ["123456789012345678"]}
]
```

The GitHub machine does all of this; nothing needs to stay switched on at home.
Until the setup below is done, every run just says "Not set up yet".

## Setup (about 10 minutes, Discord server owner + GitHub repo owner)

### 1. Make the bot

1. Go to <https://discord.com/developers/applications> and click **New Application**. Name it e.g. "Operandi Bug Bot".
2. Open **Bot** on the left. Under **Privileged Gateway Intents**, turn on **Message Content Intent** (without it the bot sees empty posts). Save.
3. On the same page click **Reset Token**, copy the token, and keep it for step 3. Treat it like a password.
4. Open **OAuth2 > URL Generator**. Tick the scope **bot**, then paste this link into your browser instead of ticking boxes (replace `APP_ID` with the **Application ID** from **General Information**):

   `https://discord.com/oauth2/authorize?client_id=APP_ID&scope=bot&permissions=326417599488`

   That number grants only: View Channels, Send Messages, Send Messages in Threads, Create Public Threads, Manage Threads (to pin and tag posts), Read Message History, Embed Links. Pick the Operandi server and authorize.

### 2. Make the forum channel

1. In Discord: **Create Channel > Forum**, name it `bug-reports`.
2. In the channel settings, **Tags**: add `Bug`, `Modo gap`, `Idea`, `Question`, and three the bot uses: `On GitHub`, `Fixed` and `Later`. Turn on **Require people to select tags**.
3. Make sure the bot's role can see the channel (it can, unless the channel is private).

### 3. Copy the IDs

Discord **User Settings > Advanced > Developer Mode** on. Then right-click the server icon > **Copy Server ID**, and right-click the forum channel > **Copy Channel ID**.

### 4. Put them on GitHub

In <https://github.com/operandi3d/operandi/settings/secrets/actions>:

- **Secrets** tab, **New repository secret**:
  - `DISCORD_BOT_TOKEN` = the bot token from step 1
  - `ANTHROPIC_API_KEY` = an Anthropic API key from <https://platform.claude.com> (optional; without it posts are copied word for word, nothing is tidied, and there's no duplicate check)
- **Variables** tab, **New repository variable**:
  - `DISCORD_GUILD_ID` = the server ID
  - `DISCORD_BUG_FORUM_ID` = the forum channel ID

### 5. Switch things on

1. **Actions > Discord bug reports > Run workflow**, mode `guide`, untick "Only print" to post the pinned "How to report a bug" note.
2. Make a test post in the forum, tagged Bug. Within 15 minutes the bot should reply with an issue link (or run the workflow by hand with mode `intake`).
3. The leaderboard names testers in public, so it starts switched off and only prints in the run log. To switch it on, add variable `LEADERBOARD_POST` = `on`. The team (Jason, Leonard, Sylvain) is always left off; `LEADERBOARD_SKIP` = comma-separated GitHub logins or Discord usernames to leave off as well.

Optional: `FEATURE_FREEZE` = `off` ends the freeze sorting (see "Sorting" above). `BUG_AI_MODEL` picks a different Claude model for the tidy-up (default `claude-opus-5-5`, low effort; a report costs a few cents at most).

## Good to know

- Bot posts carry a tag when the forum requires one, so you can leave **Require tags** on. If a Discord request fails, the workflow log includes Discord's error details.
- Posts older than 14 days are never copied, so switching on doesn't flood GitHub with old chatter.
- Discord attachment links expire, so the bot copies each attachment into a release called `discord-attachments` in this repo and links the copy from the issue (pictures show inline). Copies are as public as the forum post. To copy files for issues filed before this existed, run the workflow by hand with mode `attachments`.
- Discord text is untrusted: it's quoted, @-mentions and `#123` links are defused, and the AI step only fills in fixed fields.
- To stop everything: delete the `DISCORD_BOT_TOKEN` secret, or disable the workflow in the Actions tab.
