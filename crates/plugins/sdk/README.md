# otty-plugin-sdk

What an OTTY plugin is written with: the WIT files of the contracts, each
at the version this SDK builds (now v1: `wit/<package>/v1/`, WIT id
`@1.0.0`), the plain functions over the host operations, the key work
every plugin shares (`keys`: the keys the user gave, a key's
fingerprint, the claims of a JWT), needs, and the `export!` macro that names the plugin type and the
extension points it exports. The host's bindings read the same WIT files.

A part of a plugin is an extension point of one domain of OTTY, and each
domain has its own module and its own WIT packages, so two domains may
each have a "provider". The `agents` domain, Agents mode, is
`otty_plugin_sdk::agents`: the `Agent` and `Provider` traits and every
type only they use, with the WIT packages `otty:agents-agent` (whose
`types` interface holds the values both share, such as `ReadError`) and
`otty:agents-provider`. The host operations, keys and
needs are at the crate root and in `otty:host`, since no domain owns
them. The optional `Language` trait of the whole plugin belongs to no
domain (`otty:language`). A plugin names what it exports as
`export!(Example with agents::agent, agents::provider, language)`.

It also holds a test host, so a plugin's tests run natively with plain
`cargo test`: the host operations are served from the plugin's
`fixtures/` folder and canned HTTP answers, the files and SQLite ones
with OTTY's own code and limits (`otty-plugin-operations`). A plugin has full access
(ADR 0002), so the test host checks no call, as OTTY checks none; it
only refuses a part the manifest does not list. The test host is never
built for `wasm32-wasip2`.

An agent part does agent things only: profiles, sessions, tokens and
their money, and the commands that start the agent. It knows nothing of
accounts: `Agent::detect` says a profile is found, not logged in (with
the need that fixes it, the part's own call) or gone, never whose login
it is. Each answer carries its money: the cost the agent wrote, as it
is, else its tokens at the API price of the model that OTTY's price list
gives (`agents::price_of`, the host call `prices.price-of`), marked "at
API prices", kind by kind next to its total (`PricedCost`).
`agents::answer_cost` does both; OTTY only adds the money up. In tests, `TestHost::with_price` gives the price list.

A provider part owns its accounts. OTTY calls `Provider::accounts` with
the profile folders of the agent parts its manifest names in `logins`
(`LoginFolder::Profile`), and the part reads the logins there, keys as
text as any file. Each account has an id the part keeps
stable, also after its tokens are renewed, a name, a kind, the folders it
was found in and its needs. Where a number comes from is the plugin's
business: `read-usage` reads an account any way it can, only in the folders
of `Account::found_in`, from the provider's server with the login there,
or by asking the agent itself; the provider world imports files,
programs and hidden terminals for that. OTTY takes each number of a
reading on its own and uses it at once. A way that gives only some
numbers, such as the agent's `/usage` screen in place of the provider's
server, names the parts it could not read in `AccountUsage::missing`, from
OTTY's fixed list `agents::UsagePart`, a window by its length in minutes,
such as `UsagePart::Window(300)`. A part left out and not named is one the
account does not have; no values and an empty `missing` is an account
with no usage to show. When no way works and the part can not tell which
parts the account has, the read fails with its `ReadError`, such as
`NeedsUser` for a refused login, never with an empty answer. The
`Provider` trait docs show a partial reading, one of only missing parts,
an empty success and a failed read. In tests,
`TestHost::as_provider` runs a call of a provider part. During
`read-usage` OTTY answers `agents::price_of` too, so a provider whose
server tells nothing of what a key spent may count it from the agent's
own sessions: `agents::MonthSpend` adds up the answers of the user's
calendar month (`clock::local_offset_minutes`) kind by kind, given as
`spent_this_month` with `by_kind`, which marks it "at API prices". In
tests, `TestHost::with_local_offset_minutes` sets the user's clock.

What the user must do for an agent or a provider is the part's to say,
as a `Need`: a stable id, a title, a text and one button, a `NeedAction`
(run a command in a terminal tab, ask for a key under the part's own
slot, open an `https` page, or copy a report). A part gives it in
`ReadError::NeedsUser` when it can not read until the user acts, and in
`ProfileStatus::NotLoggedIn` for a profile the agent can not log in
with.
OTTY shows it as it is, with the plugin's name. A key the user gave for
an `ask-key` comes back to `Provider::read_usage` and `Provider::read_bill`
as a `GivenKey`, its text with its slot; `given_key(given, slot)` finds
it, and its debug output never shows the key.

A provider part that sees a login refused or expired says so with a need
of the account, in `Account::needs` or as `ReadError::NeedsUser` of a
read, such as one that runs the agent's login command in the folder the
account was found in. Whether a login expired is the plugin's call.

The texts are in the language `env::language()` names, or in English;
`env::in_language` picks one of the part's own translations.
`env::language()` gives the language OTTY shows at that call, which may
change while the plugin is loaded. A plugin with translations implements
`Language` and exports it, with nothing in its manifest: OTTY calls `Language::language_changed(tag)` when the user
picks another language, and reads the plugin's parts again at once when
it answers `true`, so its needs show in the new language. A plugin
without it is never called. In tests, `TestHost::set_language` switches
the language between two calls.

Plugin authors depend on it by git, from the `agents` branch of the OTTY
repository until OTTY tags a release with it, then by that tag; it goes
to crates.io with its first stable version. The OTTY repository holds no
plugin: the official plugins and the template each live in a repository
of their own, such as `otty-shell/otty-plugin-template`, the plugin to
start from. Only the test plugins of `otty-plugin-host` depend on it by
path.

Do not use `std::collections::HashMap` or `HashSet` in a plugin: their
random seed makes the `.wasm` import `wasi:random`, and OTTY refuses a
plugin that imports anything but `wasi:cli`, `wasi:io`, `wasi:clocks` and
`otty:*` at install. Use `BTreeMap` and `BTreeSet`.
