# Contributing to OTTY

🎈 Thanks for your help improving the project! We are so happy to have you!

> Remember - **No contribution is too small and all contributions are valued.**

#### Contributing to Code

- Use [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) (feat:, fix:, docs:, chore:, refactor:, perf:, test:, build:)
- Use [AGENTS.md](./AGENTS.md) for enriching LLM context
- Follow the [versioning policy](./docs/internal/version-control.md) when preparing a release

#### Repository setup

- Always run `pre-commit install` when setting up the repository so local commits run the configured checks.

#### Quick start

- Run the desktop app: `cargo run -p otty`
- Run a standalone widget example: `cargo run -p otty-ui-term --example full_screen`
- Run the tests: `cargo nextest run --workspace --all-features`, then the doctests, which nextest does not run: `cargo test --doc --workspace --all-features`. Install [cargo-nextest](https://nexte.st) once with `cargo install cargo-nextest --locked`. It runs each test in a process of its own and stops a test that hangs; its settings are in `.config/nextest.toml`. On macOS, run `ulimit -n 4096` in the shell first: the terminal tests start real shells in parallel and need more open files than the default limit of 256.
