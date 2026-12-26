# BunAmateur (文アマ)

BunAmateur is a Japanese grammar study app. It teaches JLPT grammar from N5 to N1 with spaced repetition. You also practice with reading passages, conjugation drills, and WaniKani if you connect an account.

Start the app on your computer. Open it in a browser, create an account, and study.

## What you can do

- Learn each grammar point from example sentences, then review due cards on a 12-stage schedule. A close miss shows as almost right. Undo covers a typo.
- Follow the JLPT Core, Genki, Tobira, or Quartet path after a short placement check.
- Pause due dates with Vacation Mode. Ghost Reviews bring missed cards back sooner. Cram Mode drills cards and leaves the schedule unchanged.
- Read graded passages or paste Japanese text in Reading Lab. Tap a word for the dictionary entry and furigana. Save words to a deck and export them for Anki.
- Drill verb and adjective forms in Conjugation Dojo, including て, ない, た, potential, ば, passive, and causative.
- Connect a WaniKani API token. BunAmateur then hides furigana on kanji you already know and scores how ready you are for each grammar point.
- Check streaks and accuracy. Export or restore study data from account settings.

You can install the web app on a phone or computer.

## What you need

- [PostgreSQL](https://www.postgresql.org/download/) 16 or later
- [Docker](https://docs.docker.com/get-docker/), or [Rust](https://rustup.rs/) stable and [Bun](https://bun.sh/) if you build from source

## Install and run

### Run with Docker

These commands build the app image and start a local database.

```bash
git clone https://github.com/ardfard/bunamateur.git
cd bunamateur

docker network create bunamateur

docker run -d --name bunamateur-db --network bunamateur \
  -e POSTGRES_USER=bunamateur \
  -e POSTGRES_PASSWORD=bunamateur \
  -e POSTGRES_DB=bunamateur \
  postgres:16

docker build -t bunamateur .

docker run --rm --network bunamateur -p 8080:8080 \
  -e DATABASE_URL="postgres://bunamateur:bunamateur@bunamateur-db:5432/bunamateur" \
  -e ENCRYPTION_KEY="$(openssl rand -hex 32)" \
  -e COOKIE_SECURE=false \
  -e APP_PUBLIC_URL="http://127.0.0.1:8080" \
  bunamateur
```

Save the `ENCRYPTION_KEY` value. BunAmateur uses that key to store a WaniKani token. A new key cannot read a token saved with the old key.

Open [http://127.0.0.1:8080](http://127.0.0.1:8080).

Stop the app with Ctrl+C. Stop the database with `docker stop bunamateur-db`.

On a later run, start the existing database, then run the app with the same `ENCRYPTION_KEY`:

```bash
docker start bunamateur-db
```

### Run from source

1. Create a PostgreSQL database named `bunamateur`.

2. Clone the repository and start the app:

```bash
git clone https://github.com/ardfard/bunamateur.git
cd bunamateur

export DATABASE_URL="postgres://YOUR_USER@127.0.0.1:5432/bunamateur"
export ENCRYPTION_KEY="$(openssl rand -hex 32)"
export COOKIE_SECURE=false

make run
```

Replace `YOUR_USER` with your PostgreSQL username. If PostgreSQL trusts local connections for that user, omit the password.

3. Open [http://127.0.0.1:8080](http://127.0.0.1:8080).

`make run` builds the web interface and the server, then starts BunAmateur. The first build compiles both.

Save `ENCRYPTION_KEY` if you plan to connect WaniKani. If the key changes, enter the token again.

## First time in the app

1. Create an account with an email address and a password. Google sign-in appears when the server has Google credentials.
2. Finish the welcome steps. Those steps are a placement check, a study path, a daily goal, and an optional WaniKani token.
3. Start a lesson from the dashboard, or open Reviews when cards are due.

| Page | Use it to |
| --- | --- |
| Dashboard | See due cards, start lessons, and change review settings |
| Reviews | Answer due grammar cards |
| Grammar | Browse the curriculum |
| Conjugation | Practice verb and adjective forms |
| Reading Lab | Read passages or analyze your own text |

Type answers with the built-in romaji input, or turn that input off and use the system Japanese IME. Review screens have keyboard shortcuts.

BunAmateur plays example sentence audio when audio files exist. Otherwise it uses the browser Japanese voice.

## Study on another device

By default the app listens on this computer only. To open it from a phone on the same network, listen on every interface and use this machine's local IP address:

```bash
HOST=0.0.0.0 make run
```

Then open `http://<this-computer-ip>:8080`.

## Optional WaniKani setup

1. Create a read-only token at [WaniKani API tokens](https://www.wanikani.com/settings/personal_access_tokens).
2. In BunAmateur, open account settings and paste the token under WaniKani.
3. Sync. BunAmateur reads kanji you have passed to Guru or higher. It uses that list for furigana and for grammar readiness scores.

## Development

Build, test, and sentence audio steps are in [docs/development.md](docs/development.md).

## Contributing

Report bugs and lesson mistakes on [GitHub Issues](https://github.com/ardfard/bunamateur/issues).

1. Open an issue that describes the problem or the change.
2. Fork the repository, create a branch, and run the app and tests with [docs/development.md](docs/development.md).
3. Open a pull request that says what changed and how you checked it.

Grammar lesson files are documented in [content/lessons/README.md](content/lessons/README.md).
