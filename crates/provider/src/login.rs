//! The claude.ai login: one owner of the subscription credential, for every
//! Anthropic endpoint the harness uses (the Messages API, the usage meter,
//! dictation).
//!
//! **The harness's own login.** It signs in as Claude Code does, with Claude
//! Code's public OAuth client, PKCE and scopes (all read from Claude Code
//! 2.1.310's `rn()` config and `wVr`, `Tqo` and its refresh function), so
//! every endpoint that accepts Claude Code's token accepts this one. It is a
//! second login beside Claude Code's: refresh tokens rotate, so sharing one
//! would sign the other out. Claude Code's `~/.claude/.credentials.json` is
//! never touched.
//!
//! **Internal state.** The tokens are a row of the `login` table in a
//! database of its own, which only its user can read. Every brain on the
//! machine uses the machine's ([`Login::shared`]), unless told another
//! (`--login DB`), so Max signs in once whatever the brains are called. A
//! database that is not there is signed out; only a sign-in makes it.
//!
//! Never with a brain's records: agents read, copy and dump those, and what
//! a command prints is kept for good. Told to use a brain's database, a brain
//! signs in to `login.sqlite` beside it. Tokens an older build left with the
//! records are used where they are, until the unit's next relaunch moves them
//! out ([`Login::separate`]). Both rules are [`Login::file`]'s, so a running
//! brain follows the move.
//!
//! **Kept fresh.** An access token lasts about 8 hours; it is refreshed
//! from a random point 1 to 2 hours before it expires, so the brains that
//! share a login do not all refresh at once, and again when a request is
//! refused with 401. Refresh tokens rotate, so one must never be spent
//! twice: a refresh first claims the row in a transaction, which also
//! reads it again, and only the claimant sends the old refresh token. The
//! claim is a column, not a transaction held across the request, so the
//! brain's own commits to the file never wait on the network. A process
//! that finds the row claimed uses the token it has while that is still
//! valid, else waits for the claimant's; a claim left by a crash lapses
//! after a minute, and a claimant whose claim lapsed during a slow request
//! neither clears another's claim nor signs out a login another has since
//! refreshed. A refresh token the endpoint says is no good, or a fresh access token
//! the API still refuses with 401, while the row still holds it, signs the
//! harness out: the tokens are deleted and [`LoginError::SignedOut`] says
//! so.
//!
//! **Signing in once.** [`Login::begin`] gives the URL Max opens; claude.ai
//! then shows him a code (`CODE#STATE`; the code alone will do), which
//! [`Login::finish`] exchanges for the tokens.
//! What `begin` made (the PKCE verifier and state) waits in the row, so the
//! two halves can run in different processes.

use std::ffi::OsString;
use std::fmt;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use harness_runtime::Cancel;
use ring::rand::{SecureRandom, SystemRandom};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::{Value, json};

const CLIENT_ID: &str = "9d1c250a-e61b-44d9-88ed-5944d1962f5e";
const AUTHORIZE: &str = "https://claude.com/cai/oauth/authorize";
const TOKEN_HOST: &str = "platform.claude.com";
const TOKEN_PATH: &str = "/v1/oauth/token";
const REDIRECT: &str = "https://platform.claude.com/oauth/code/callback";
/// What a sign-in asks for. A refresh asks for the same less
/// `org:create_api_key`, which the token endpoint refuses on a refresh
/// (`invalid_scope`), as Claude Code 2.1.312's refresh (`Vse`) does: it
/// sends `zxt()`, its sign-in scopes less that one.
const SCOPES: &str = "org:create_api_key user:profile user:inference \
    user:sessions:claude_code user:mcp_servers user:file_upload";
const REFRESH_SCOPES: &str = "user:profile user:inference \
    user:sessions:claude_code user:mcp_servers user:file_upload";

/// How long before expiry a refresh starts: at least the first, plus up to
/// the second at random.
const EARLY: Duration = Duration::from_secs(3600);
const JITTER: Duration = Duration::from_secs(3600);
/// How long a claim to refresh lasts: far longer than the token endpoint
/// takes to answer.
const CLAIM: Duration = Duration::from_secs(60);

const TABLE: &str = "
CREATE TABLE IF NOT EXISTS login (
    one INTEGER PRIMARY KEY CHECK (one = 1),
    access TEXT,
    refresh TEXT,
    expires_at INTEGER,
    refresh_at INTEGER,
    claimed_until INTEGER NOT NULL DEFAULT 0,
    verifier TEXT,
    state TEXT
) STRICT;
INSERT OR IGNORE INTO login (one) VALUES (1);
";

/// The harness's own claude.ai login.
#[derive(Clone, Debug)]
pub struct Login {
    db: PathBuf,
}

/// An access token, valid when it was read. It has no `Debug` or `Display`,
/// so it cannot be printed by accident.
pub struct Token(String);

/// Why there is no usable token. It never contains a token.
#[derive(Debug)]
pub enum LoginError {
    /// There are no tokens: never signed in, or the endpoint rejected the
    /// refresh token. Only Max signing in again ends it.
    SignedOut,
    /// The database or the token endpoint failed; it may pass.
    Failed(String),
}

/// The tokens as the row holds them.
struct Tokens {
    access: String,
    refresh: String,
    /// Unix milliseconds.
    expires_at: i64,
    refresh_at: i64,
}

impl Login {
    /// The machine's login, shared by every brain on it that names no
    /// other: `login.sqlite` beside the machine's brains and builds, in
    /// `$XDG_DATA_HOME/agent-harness`, else `$HOME/.local/share/agent-harness`.
    /// The caller reads the two from its environment.
    pub fn shared(
        xdg_data_home: Option<OsString>,
        home: Option<OsString>,
    ) -> Result<Login, LoginError> {
        let data = match (xdg_data_home, home) {
            (Some(dir), _) if !dir.is_empty() => PathBuf::from(dir),
            (_, Some(home)) if !home.is_empty() => PathBuf::from(home).join(".local/share"),
            _ => {
                return Err(LoginError::Failed(
                    "neither XDG_DATA_HOME nor HOME is set, so the machine's login \
                     (agent-harness/login.sqlite in the user's data directory) cannot be \
                     found: name one with --login DB"
                        .into(),
                ));
            }
        };
        Ok(Login::at(data.join("agent-harness/login.sqlite")))
    }

    /// The login kept in the database at `db`, or beside it ([`Login::file`]).
    pub fn at(db: PathBuf) -> Login {
        Login { db }
    }

    /// The database that holds the login: the one named, unless that is a
    /// brain's and has no tokens, then `login.sqlite` beside it.
    pub fn file(&self) -> Result<PathBuf, LoginError> {
        if there(&self.db)? {
            let db = connect(&self.db)?;
            if table(&db, "record")? && self.read(&db)?.is_none() {
                return Ok(self.apart());
            }
        }
        Ok(self.db.clone())
    }

    fn apart(&self) -> PathBuf {
        self.db.with_file_name("login.sqlite")
    }

    /// Move the login out of the database named, a brain's, to `login.sqlite`
    /// beside it, leaving none of its bytes behind. Every process that reads
    /// the login by [`Login::file`] follows; one of a build without it would
    /// be signed out.
    ///
    /// A refresh writes its tokens where it claimed them, so none may be
    /// under way: the claim is looked at under the lock that a refresh takes
    /// to make one, and the lock is held until the old copy is gone. A crash
    /// before that leaves the old copy the one in use, and this copies it
    /// again when next called.
    pub fn separate(&self) -> Result<(), LoginError> {
        let mut db = connect(&self.db)?;
        db.pragma_update(None, "secure_delete", true)
            .map_err(failed)?;
        let tx = immediate(&mut db)?;
        if self.read(&tx)?.is_some() {
            let claimed: i64 = tx
                .query_row("SELECT claimed_until FROM login", [], |row| row.get(0))
                .map_err(failed)?;
            if claimed != 0 {
                return Err(LoginError::Failed(
                    "it stays there for now, since a refresh has claimed it".into(),
                ));
            }
            let apart = Login::at(self.apart());
            let to = connect(&apart.db)?;
            apart.private()?;
            to.execute_batch(TABLE).map_err(failed)?;
            to.execute("ATTACH ? AS brain", [self.db.to_string_lossy()])
                .map_err(failed)?;
            to.execute(
                "INSERT OR REPLACE INTO main.login \
                 (one, access, refresh, expires_at, refresh_at, claimed_until) \
                 SELECT one, access, refresh, expires_at, refresh_at, claimed_until \
                 FROM brain.login",
                [],
            )
            .map_err(failed)?;
        }
        tx.execute_batch("DROP TABLE IF EXISTS login")
            .map_err(failed)?;
        tx.commit().map_err(failed)?;
        // The log keeps the pages as they were until it is cut. A cut waits
        // for the log's readers with the write lock held, so each try is
        // short, for the brain's commits.
        db.busy_timeout(Duration::from_millis(500))
            .map_err(failed)?;
        for _ in 0..30 {
            let busy: bool = db
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))
                .map_err(failed)?;
            if !busy {
                return Ok(());
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        Err(LoginError::Failed(format!(
            "it has moved, but {}'s log was in use for a minute, so it was not cut and may \
             hold a copy until it is written over",
            self.db.display()
        )))
    }

    /// Whether there are tokens: the harness is signed in, though the
    /// access token may be due for a refresh.
    pub fn signed_in(&self) -> Result<bool, LoginError> {
        match self.open() {
            Ok(db) => Ok(self.read(&db)?.is_some()),
            Err(LoginError::SignedOut) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// The current access token, refreshed first if it is due, or why there
    /// is none.
    pub fn token(&self) -> Result<Token, LoginError> {
        self.following(|| self.current())
    }

    fn current(&self) -> Result<Token, LoginError> {
        let tokens = self.read(&self.open()?)?.ok_or(LoginError::SignedOut)?;
        if now_ms() < tokens.refresh_at {
            return Ok(Token(tokens.access));
        }
        match self.refresh(None) {
            // A failed early refresh leaves the token it was replacing.
            Err(LoginError::Failed(_)) if now_ms() < tokens.expires_at => Ok(Token(tokens.access)),
            result => result,
        }
    }

    /// A fresh token after `stale` was refused with 401: the row's, if
    /// another request has refreshed it since, else a new one.
    pub fn refused(&self, stale: &Token) -> Result<Token, LoginError> {
        self.following(|| self.refresh(Some(stale)))
    }

    /// What `ask` gives, asked again if it found no tokens because
    /// [`Login::separate`] had just moved them.
    fn following<T>(&self, ask: impl Fn() -> Result<T, LoginError>) -> Result<T, LoginError> {
        let file = self.file()?;
        match ask() {
            Err(LoginError::SignedOut) if self.file()? != file => ask(),
            result => result,
        }
    }

    /// Sign out after even the token [`Login::refused`] gave was refused,
    /// `why`: no refresh will make this login usable, so only Max signing in
    /// again does. Signed out only if the row still holds `token`: a
    /// sign-in may have replaced it since.
    pub fn revoked(&self, token: &Token, why: &str) -> LoginError {
        let cleared = self.open().and_then(|db| {
            db.execute(
                "UPDATE login SET access = NULL, refresh = NULL, expires_at = NULL, \
                 refresh_at = NULL WHERE access = ?",
                [&token.0],
            )
            .map_err(failed)
        });
        match cleared {
            Ok(0) => LoginError::Failed(format!("a token was refused, {why}")),
            Ok(_) => {
                errln!("harness: login: a fresh token was refused, {why}: signed out");
                LoginError::SignedOut
            }
            Err(e) => e,
        }
    }

    /// Refresh the token whenever it is due, on a thread of its own, so a
    /// login left idle for days is still fresh when it is next used.
    pub fn keep_fresh(&self) {
        let login = self.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(600));
                if let Err(LoginError::Failed(e)) = login.token() {
                    errln!("harness: login: {e}");
                }
            }
        });
    }

    /// Start a sign-in: the URL Max opens. Its verifier and state wait in
    /// the row for [`Login::finish`].
    pub fn begin(&self) -> Result<String, LoginError> {
        let verifier = base64url(&random::<32>()?);
        let state = base64url(&random::<32>()?);
        let challenge =
            base64url(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()).as_ref());
        let db = self.create()?;
        db.execute_batch(TABLE).map_err(failed)?;
        db.execute(
            "UPDATE login SET verifier = ?, state = ?",
            params![verifier, state],
        )
        .map_err(failed)?;
        let query = [
            ("code", "true"),
            ("client_id", CLIENT_ID),
            ("response_type", "code"),
            ("redirect_uri", REDIRECT),
            ("scope", SCOPES),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", &state),
        ];
        Ok(format!("{AUTHORIZE}?{}", form(&query)))
    }

    /// Finish a sign-in with the code claude.ai showed Max (`CODE#STATE`,
    /// or the code alone).
    pub fn finish(&self, pasted: &str) -> Result<(), LoginError> {
        let db = match self.open() {
            Err(LoginError::SignedOut) => Err(LoginError::Failed(format!(
                "no sign-in was started on {}: start one, then paste its code",
                self.db.display()
            ))),
            db => db,
        }?;
        let pending: Option<(String, String)> = db
            .query_row(
                "SELECT verifier, state FROM login WHERE verifier IS NOT NULL",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(failed)?;
        let Some((verifier, expected)) = pending else {
            return Err(LoginError::Failed(
                "no sign-in was started: start one, then paste its code".into(),
            ));
        };
        // claude.ai shows CODE#STATE; a code alone is taken as this
        // sign-in's.
        let (code, state) = match pasted.trim().split_once('#') {
            Some((code, state)) => (code, state),
            None => (pasted.trim(), expected.as_str()),
        };
        if state != expected {
            return Err(LoginError::Failed(
                "the code is from another sign-in: open the latest URL".into(),
            ));
        }
        let response = post(&json!({
            "grant_type": "authorization_code",
            "code": code,
            "redirect_uri": REDIRECT,
            "client_id": CLIENT_ID,
            "code_verifier": verifier,
            "state": state,
        }))
        .map_err(|e| LoginError::Failed(e.why))?;
        let tokens = tokens_from(&response, None)?;
        self.private()?;
        db.execute(
            "UPDATE login SET verifier = NULL, state = NULL, claimed_until = 0",
            [],
        )
        .map_err(failed)?;
        write(&db, &tokens)
    }

    /// Refresh, unless the row, read again, already holds a token newer
    /// than the one that was due (or `stale`).
    fn refresh(&self, stale: Option<&Token>) -> Result<Token, LoginError> {
        let mut db = self.open()?;
        let (tokens, mine) = loop {
            let tx = immediate(&mut db)?;
            let tokens = self.read(&tx)?.ok_or(LoginError::SignedOut)?;
            let moved_on = match stale {
                Some(stale) => stale.0 != tokens.access,
                None => now_ms() < tokens.refresh_at,
            };
            if moved_on {
                return Ok(Token(tokens.access));
            }
            let claimed: i64 = tx
                .query_row("SELECT claimed_until FROM login", [], |row| row.get(0))
                .map_err(failed)?;
            let mine = now_ms() + CLAIM.as_millis() as i64;
            // One past a whole claim from now is by a clock since put back.
            if claimed <= now_ms() || claimed > mine {
                tx.execute("UPDATE login SET claimed_until = ?", [mine])
                    .map_err(failed)?;
                tx.commit().map_err(failed)?;
                break (tokens, mine);
            }
            drop(tx);
            // Another process is refreshing: its token, once it has one.
            if stale.is_none() && now_ms() < tokens.expires_at {
                return Ok(Token(tokens.access));
            }
            std::thread::sleep(Duration::from_millis(500));
        };
        let response = post(&json!({
            "grant_type": "refresh_token",
            "refresh_token": tokens.refresh,
            "client_id": CLIENT_ID,
            "scope": REFRESH_SCOPES,
        }));
        // Only while the claim is still this one's: one that lapsed during a
        // slow request may be another's now.
        let unclaim = |db: &Connection| {
            db.execute(
                "UPDATE login SET claimed_until = 0 WHERE claimed_until = ?",
                [mine],
            )
            .map_err(failed)
        };
        match response {
            Ok(response) => {
                let fresh = tokens_from(&response, Some(&tokens.refresh))?;
                write(&db, &fresh)?;
                unclaim(&db)?;
                Ok(Token(fresh.access))
            }
            Err(e) if e.rejected => {
                unclaim(&db)?;
                // Signed out only if the row still holds the rejected token:
                // a sign-in or another refresh may have replaced it since.
                let cleared = db
                    .execute(
                        "UPDATE login SET access = NULL, refresh = NULL, expires_at = NULL, \
                         refresh_at = NULL WHERE refresh = ?",
                        [&tokens.refresh],
                    )
                    .map_err(failed)?;
                if cleared == 0 {
                    return self.token();
                }
                errln!("harness: login: {}: signed out", e.why);
                Err(LoginError::SignedOut)
            }
            Err(e) => {
                unclaim(&db)?;
                Err(LoginError::Failed(e.why))
            }
        }
    }

    /// Make the database, and the journal beside it, readable by its owner
    /// alone, before it holds tokens.
    fn private(&self) -> Result<(), LoginError> {
        let file = self.file()?;
        for suffix in ["", "-wal", "-shm"] {
            let mut path = file.clone().into_os_string();
            path.push(suffix);
            match std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(LoginError::Failed(format!(
                        "cannot make {} private: {e}",
                        file.display()
                    )));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The login's database, or [`LoginError::SignedOut`] if there is
    /// none: nothing was ever signed in there. Only [`Login::create`] makes
    /// one.
    fn open(&self) -> Result<Connection, LoginError> {
        let file = self.file()?;
        match there(&file)? {
            true => connect(&file),
            false => Err(LoginError::SignedOut),
        }
    }

    /// The login's database, made with its directory if there is none, for
    /// a sign-in.
    fn create(&self) -> Result<Connection, LoginError> {
        let file = self.file()?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| {
                LoginError::Failed(format!(
                    "cannot make {} for the login's database: {e}",
                    dir.display()
                ))
            })?;
        }
        connect(&file)
    }

    /// The tokens, if there are any. Only reads, so it is cheap to ask
    /// often: a database never signed in has no table.
    fn read(&self, db: &Connection) -> Result<Option<Tokens>, LoginError> {
        if !table(db, "login")? {
            return Ok(None);
        }
        db.query_row(
            "SELECT access, refresh, expires_at, refresh_at FROM login WHERE access IS NOT NULL",
            [],
            |row| {
                Ok(Tokens {
                    access: row.get(0)?,
                    refresh: row.get(1)?,
                    expires_at: row.get(2)?,
                    refresh_at: row.get(3)?,
                })
            },
        )
        .optional()
        .map_err(failed)
    }
}

fn there(file: &Path) -> Result<bool, LoginError> {
    file.try_exists().map_err(|e| {
        LoginError::Failed(format!(
            "cannot tell whether the login's database {} is there: {e}",
            file.display()
        ))
    })
}

fn connect(file: &Path) -> Result<Connection, LoginError> {
    let db = Connection::open(file).map_err(|e| {
        LoginError::Failed(format!(
            "the login's database {} does not open: {e}",
            file.display()
        ))
    })?;
    db.busy_timeout(Duration::from_secs(5)).map_err(failed)?;
    Ok(db)
}

/// Whether `db` has the table `name`.
fn table(db: &Connection, name: &str) -> Result<bool, LoginError> {
    db.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE name = ?)",
        [name],
        |row| row.get(0),
    )
    .map_err(failed)
}

/// Put `tokens` in the row.
fn write(db: &Connection, tokens: &Tokens) -> Result<(), LoginError> {
    db.execute(
        "UPDATE login SET access = ?, refresh = ?, expires_at = ?, refresh_at = ?",
        params![
            tokens.access,
            tokens.refresh,
            tokens.expires_at,
            tokens.refresh_at
        ],
    )
    .map_err(failed)?;
    Ok(())
}

fn immediate(db: &mut Connection) -> Result<Transaction<'_>, LoginError> {
    db.transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(failed)
}

fn failed(e: rusqlite::Error) -> LoginError {
    LoginError::Failed(format!("the login's database: {e}"))
}

impl Token {
    /// The `Authorization` header's value.
    pub fn bearer(&self) -> String {
        format!("Bearer {}", self.0)
    }
}

/// Why the token endpoint gave no tokens. `rejected` when it said the grant
/// itself is no good (`invalid_grant`, or a 401), so asking again never helps.
/// Any other refusal is of the request, or passes: a scope or a field it does
/// not take, a limit, an outage. It leaves the grant good.
struct Refused {
    why: String,
    rejected: bool,
}

/// The token endpoint's answer to `body`, as JSON.
fn post(body: &Value) -> Result<Value, Refused> {
    let fail = |why: String| Refused {
        why: format!("the claude.ai token endpoint: {why}"),
        rejected: false,
    };
    let tls = harness_http::tls().map_err(|e| fail(e.0))?;
    let body = body.to_string();
    let headers = [
        ("content-type", "application/json"),
        ("user-agent", concat!("harness/", env!("CARGO_PKG_VERSION"))),
    ];
    let mut response = harness_http::exchange(
        &tls,
        "POST",
        TOKEN_HOST,
        TOKEN_PATH,
        &headers,
        body.as_bytes(),
        &Cancel::new(),
    )
    .map_err(|e| fail(e.to_string()))?;
    let mut text = String::new();
    response
        .body
        .read_to_string(&mut text)
        .map_err(|e| fail(e.to_string()))?;
    let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if response.status != 200 {
        // The error body names the error and never echoes a token.
        let why = parsed["error_description"]
            .as_str()
            .or(parsed["error"]["message"].as_str())
            .or(parsed["error"].as_str())
            .unwrap_or("");
        return Err(Refused {
            rejected: response.status == 401 || parsed["error"] == "invalid_grant",
            ..fail(format!("{} {why:.200}", response.status))
        });
    }
    Ok(parsed)
}

/// The tokens in the endpoint's `response`. A refresh that returns no new
/// refresh token keeps `refresh`.
fn tokens_from(response: &Value, refresh: Option<&str>) -> Result<Tokens, LoginError> {
    let missing = |name| LoginError::Failed(format!("the claude.ai token endpoint sent no {name}"));
    let access = response["access_token"]
        .as_str()
        .ok_or(missing("access_token"))?;
    let refresh = response["refresh_token"]
        .as_str()
        .or(refresh)
        .ok_or(missing("refresh_token"))?;
    let lifetime = response["expires_in"]
        .as_i64()
        .ok_or(missing("expires_in"))?
        * 1000;
    let jitter = (u64::from_le_bytes(random::<8>()?) % JITTER.as_millis() as u64) as i64;
    let early = (EARLY.as_millis() as i64 + jitter).min(lifetime / 2);
    let now = now_ms();
    Ok(Tokens {
        access: access.to_owned(),
        refresh: refresh.to_owned(),
        expires_at: now + lifetime,
        refresh_at: now + lifetime - early,
    })
}

fn random<const N: usize>() -> Result<[u8; N], LoginError> {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| LoginError::Failed("the system has no randomness to give".into()))?;
    Ok(bytes)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Base64url with no padding, as PKCE wants.
fn base64url(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(DIGITS[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

/// `application/x-www-form-urlencoded`, for the authorize URL's query.
fn form(pairs: &[(&str, &str)]) -> String {
    let encode = |s: &str| {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    (b as char).to_string()
                }
                b' ' => "+".into(),
                _ => format!("%{b:02X}"),
            })
            .collect::<String>()
    };
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

impl fmt::Display for LoginError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            LoginError::SignedOut => write!(
                f,
                "login: the harness is not signed in to claude.ai: sign in on its page \
                 (Sign in), or from a clone of the harness with `cargo run -p harness-provider \
                 --bin harness-api -- [--login DB] login`"
            ),
            LoginError::Failed(why) => write!(f, "login: {why}"),
        }
    }
}

impl std::error::Error for LoginError {}
