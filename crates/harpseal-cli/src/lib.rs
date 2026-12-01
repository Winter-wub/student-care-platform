//! The `harpseal` command line, as a library each Deployment's binary
//! calls with its own built [`Deployment`] (the example's is
//! `deployments/example/native/src/bin/harpseal.rs`):
//!
//! ```text
//! harpseal migrate
//! harpseal staff create --admin --email admin@sealbay.example [--name "Ada"]
//!                       [--password PW | --password-stdin] [--force]
//! harpseal staff create --email officer@sealbay.example --role Officer [--role ..]
//! harpseal staff rename --email officer@sealbay.example --name "Pim Officer"
//! harpseal staff bootstrap-sql --email admin@sealbay.example --out first-admin.sql
//!                              [--name "Ada"] [--password-stdin]
//! harpseal backup ./backups/2026-11-07
//! harpseal restore ./backups/2026-11-07 [--force] [--drop-sessions]
//! ```
//!
//! `staff create` migrates first. Without `--password` or
//! `--password-stdin` it generates a temporary password, prints it once and
//! the Staff member must change it at first sign-in. `--admin` gives the
//! `Administrator` Role, creating it with every declared Permission when
//! the database has none. When the Role already exists (usually seeded
//! from `[roles]` in `deployment.toml`), the TOML wins: the Role is left as
//! it is and a warning lists the declared Permissions it lacks. `--admin`
//! is refused once any Staff exists unless `--force` is given. Passwords on the command line end up in shell
//! history: prefer `--password-stdin` or the generated one.
//!
//! `staff rename` sets the display name of the Staff member signed in as
//! `--email` (trimmed, 1 to 100 characters, no control characters); the
//! email never changes. Audited as `staff.rename` by the system actor.
//!
//! `staff bootstrap-sql` is the first Administrator for a database this
//! binary cannot reach (Cloudflare D1): it writes, to a new file `--out`,
//! the SQL to run with `wrangler d1 execute <db> --remote --file`. It
//! touches no database. The SQL is single-use: every statement is guarded,
//! so it does nothing once any Staff member exists (see
//! [`harpseal::first_administrator`]). The file holds the Argon2id hash,
//! never the password; the generated temporary password is printed once,
//! as for `staff create`. `--password` is refused here (shell history).
//! Build it from the same commit as the Worker, so the Administrator Role
//! gets the same declared Permissions.
//!
//! `backup DIR` writes every table and every FileStore object a row
//! points at to a new (or empty) directory, through the Deployment's ports
//! ([`harpseal::backup`] has the format). Stop the server first: the dump
//! is not one transaction. The directory holds password hashes and session
//! ids, so keep it as safe as the database. `restore DIR` loads it into an
//! empty database (fresh, not even `migrate`d: `migrate` seeds `[roles]`),
//! applying the backup's migrations first and the newer ones after the
//! rows; `--force` deletes the rows of every table in the backup first and
//! keeps the schema and any table not in the backup; `--drop-sessions`
//! ends every restored Staff and App Session. Stop the server for both. Both print one line per table. D1 Deployments: this binary runs
//! natively with no D1 adapter, so use `wrangler d1 export` for now, and
//! `staff bootstrap-sql` for the first Administrator.

#![warn(missing_docs)]
#![forbid(unsafe_code)]

mod backup;

use std::path::PathBuf;

use harpseal::{ADMINISTRATOR_ROLE, Actor, Deployment, NewStaff, RequestCtx};

pub use backup::{DirBackup, backup, restore};

/// How to run it.
pub const USAGE: &str = "usage:
  harpseal migrate
  harpseal staff create --email EMAIL [--admin] [--role ROLE]... [--name NAME]
                        [--password PW | --password-stdin] [--force]
  harpseal staff rename --email EMAIL --name NAME
  harpseal staff bootstrap-sql --email EMAIL --out FILE [--name NAME] [--password-stdin]
  harpseal backup DIR
  harpseal restore DIR [--force] [--drop-sessions]";

/// A parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Command {
    /// `migrate`.
    Migrate,
    /// `staff create ..`.
    CreateStaff(StaffArgs),
    /// `staff rename --email EMAIL --name NAME`.
    RenameStaff {
        /// `--email`: whose display name.
        email: String,
        /// `--name`: the new display name.
        name: String,
    },
    /// `staff bootstrap-sql ..`: the first Administrator as SQL for D1.
    BootstrapSql(BootstrapArgs),
    /// `backup DIR`.
    Backup(PathBuf),
    /// `restore DIR [--force] [--drop-sessions]`.
    Restore {
        /// The backup directory.
        dir: PathBuf,
        /// Delete the rows of every table in the backup first.
        force: bool,
        /// End every restored Staff and App Session.
        drop_sessions: bool,
    },
    /// `help`, `-h`, `--help`.
    Help,
}

/// Where the new Staff member's password comes from.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PasswordSource {
    /// `--password PW`.
    Given(String),
    /// `--password-stdin`: one line from standard input.
    Stdin,
    /// Neither: a temporary password is generated and printed once.
    Generate,
}

impl core::fmt::Debug for PasswordSource {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            PasswordSource::Given(_) => "Given([redacted])",
            PasswordSource::Stdin => "Stdin",
            PasswordSource::Generate => "Generate",
        })
    }
}

/// Options of `staff create`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct StaffArgs {
    /// `--email`.
    pub email: String,
    /// `--name`; the email's local part otherwise.
    pub name: Option<String>,
    /// `--admin`: the Administrator Role.
    pub admin: bool,
    /// `--role`, repeatable.
    pub roles: Vec<String>,
    /// `--password` / `--password-stdin` / generated.
    pub password: PasswordSource,
    /// `--force`: allow `--admin` when Staff already exist.
    pub force: bool,
}

impl StaffArgs {
    /// `staff create --email EMAIL` with nothing else.
    pub fn new(email: &str) -> Self {
        Self {
            email: email.into(),
            name: None,
            admin: false,
            roles: Vec::new(),
            password: PasswordSource::Generate,
            force: false,
        }
    }
}

/// Options of `staff bootstrap-sql`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct BootstrapArgs {
    /// `--email`.
    pub email: String,
    /// `--name`; the email's local part otherwise.
    pub name: Option<String>,
    /// `--password-stdin`, or generated ([`PasswordSource::Given`] is
    /// never parsed here).
    pub password: PasswordSource,
    /// `--out`: the SQL file to create (it must not exist).
    pub out: PathBuf,
}

impl BootstrapArgs {
    /// `staff bootstrap-sql --email EMAIL --out OUT` with nothing else.
    pub fn new(email: &str, out: impl Into<PathBuf>) -> Self {
        Self {
            email: email.into(),
            name: None,
            password: PasswordSource::Generate,
            out: out.into(),
        }
    }
}

/// Why a command failed.
#[derive(Debug)]
#[non_exhaustive]
pub enum CliError {
    /// The command line is wrong; print [`USAGE`].
    Usage(String),
    /// The command was understood and refused.
    Refused(String),
    /// The Core failed.
    Core(harpseal::Error),
}

impl core::fmt::Display for CliError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            CliError::Usage(m) => write!(f, "{m}\n{USAGE}"),
            CliError::Refused(m) => f.write_str(m),
            CliError::Core(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CliError {}

impl From<harpseal::Error> for CliError {
    fn from(e: harpseal::Error) -> Self {
        CliError::Core(e)
    }
}

/// Parses the arguments after the program name.
pub fn parse(args: &[String]) -> Result<Command, CliError> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["help" | "-h" | "--help", ..] => Ok(Command::Help),
        ["migrate"] => Ok(Command::Migrate),
        ["staff", "create", rest @ ..] => parse_staff(rest).map(Command::CreateStaff),
        ["staff", "rename", rest @ ..] => parse_rename(rest),
        ["staff", "bootstrap-sql", rest @ ..] => parse_bootstrap(rest).map(Command::BootstrapSql),
        ["backup", dir] if !dir.starts_with('-') => Ok(Command::Backup(dir.into())),
        ["restore", rest @ ..] => parse_restore(rest),
        _ => Err(CliError::Usage(format!(
            "unknown command `{}`",
            args.join(" ")
        ))),
    }
}

fn parse_restore(rest: &[&str]) -> Result<Command, CliError> {
    let (mut dir, mut force, mut drop_sessions) = (None, false, false);
    for w in rest {
        match *w {
            "--force" => force = true,
            "--drop-sessions" => drop_sessions = true,
            flag if flag.starts_with('-') => {
                return Err(CliError::Usage(format!("unknown option `{flag}`")));
            }
            d if dir.is_none() => dir = Some(PathBuf::from(d)),
            _ => return Err(CliError::Usage("restore takes one directory".into())),
        }
    }
    let dir = dir.ok_or_else(|| CliError::Usage("restore needs a directory".into()))?;
    Ok(Command::Restore {
        dir,
        force,
        drop_sessions,
    })
}

fn parse_rename(rest: &[&str]) -> Result<Command, CliError> {
    let (mut email, mut name) = (None, None);
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        let slot = match *flag {
            "--email" => &mut email,
            "--name" => &mut name,
            other => return Err(CliError::Usage(format!("unknown option `{other}`"))),
        };
        let v = it
            .next()
            .ok_or_else(|| CliError::Usage(format!("{flag} needs a value")))?;
        *slot = Some(v.to_string());
    }
    match (email, name) {
        (Some(email), Some(name)) => Ok(Command::RenameStaff { email, name }),
        (None, _) => Err(CliError::Usage("--email is required".into())),
        (_, None) => Err(CliError::Usage("--name is required".into())),
    }
}

fn parse_bootstrap(rest: &[&str]) -> Result<BootstrapArgs, CliError> {
    let mut a = BootstrapArgs::new("", "");
    let mut it = rest.iter();
    let value = |flag: &str, v: Option<&&str>| {
        v.map(|v| v.to_string())
            .ok_or_else(|| CliError::Usage(format!("{flag} needs a value")))
    };
    while let Some(flag) = it.next() {
        match *flag {
            "--email" => a.email = value(flag, it.next())?,
            "--name" => a.name = Some(value(flag, it.next())?),
            "--out" => a.out = PathBuf::from(value(flag, it.next())?),
            "--password-stdin" => a.password = PasswordSource::Stdin,
            "--password" => {
                return Err(CliError::Usage(
                    "--password is not accepted here (shell history): use --password-stdin or \
                     the generated temporary password"
                        .into(),
                ));
            }
            other => return Err(CliError::Usage(format!("unknown option `{other}`"))),
        }
    }
    if a.email.is_empty() {
        return Err(CliError::Usage("--email is required".into()));
    }
    if a.out.as_os_str().is_empty() {
        return Err(CliError::Usage("--out is required".into()));
    }
    Ok(a)
}

fn parse_staff(rest: &[&str]) -> Result<StaffArgs, CliError> {
    let mut a = StaffArgs::new("");
    let mut it = rest.iter();
    let value = |flag: &str, v: Option<&&str>| {
        v.map(|v| v.to_string())
            .ok_or_else(|| CliError::Usage(format!("{flag} needs a value")))
    };
    while let Some(flag) = it.next() {
        match *flag {
            "--email" => a.email = value(flag, it.next())?,
            "--name" => a.name = Some(value(flag, it.next())?),
            "--role" => a.roles.push(value(flag, it.next())?),
            "--password" => a.password = PasswordSource::Given(value(flag, it.next())?),
            "--password-stdin" => a.password = PasswordSource::Stdin,
            "--admin" => a.admin = true,
            "--force" => a.force = true,
            other => return Err(CliError::Usage(format!("unknown option `{other}`"))),
        }
    }
    if a.email.is_empty() {
        return Err(CliError::Usage("--email is required".into()));
    }
    Ok(a)
}

/// `migrate`: applies pending migrations and the `[roles]` seed; returns a
/// one-line report.
pub async fn migrate(d: &Deployment) -> Result<String, CliError> {
    let r = d.migrate().await?;
    let mut line = format!(
        "migrations: {} applied, {} already done",
        r.applied.len(),
        r.skipped
    );
    for n in &r.notices {
        line.push_str("\nnotice: ");
        line.push_str(n);
    }
    Ok(line)
}

/// What `staff create` did.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Created {
    /// `staff.id`.
    pub staff_id: String,
    /// The generated temporary password, to print once.
    pub temporary_password: Option<String>,
    /// Whether the Administrator Role had to be created.
    pub created_admin_role: bool,
    /// With `--admin` on an existing Administrator Role: declared
    /// Permissions it does not grant (the TOML wins; printed as a warning).
    pub missing_admin_permissions: Vec<String>,
}

impl core::fmt::Debug for Created {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Created")
            .field("staff_id", &self.staff_id)
            .field("created_admin_role", &self.created_admin_role)
            .field("missing_admin_permissions", &self.missing_admin_permissions)
            .finish_non_exhaustive()
    }
}

/// `staff create`. `password` is the resolved password (`None`
/// generates a temporary one); `a.password` only says where it came from.
pub async fn create_staff(
    d: &Deployment,
    a: &StaffArgs,
    password: Option<String>,
) -> Result<Created, CliError> {
    d.migrate().await?;
    let services = d.services();
    let ctx = RequestCtx::default();
    if a.admin && !a.force && harpseal::staff_count(services).await? > 0 {
        return Err(CliError::Refused(
            "Staff already exist; add --force to create another Administrator".into(),
        ));
    }
    let mut created_admin_role = false;
    let mut missing_admin_permissions = Vec::new();
    let mut roles = a.roles.clone();
    if a.admin {
        let all: Vec<&str> = d.permissions().iter().map(|p| p.id).collect();
        created_admin_role =
            harpseal::ensure_role(services, &Actor::System, ADMINISTRATOR_ROLE, &all, &ctx).await?;
        if !created_admin_role {
            let held = harpseal::role_permissions(services, ADMINISTRATOR_ROLE).await?;
            missing_admin_permissions = all
                .iter()
                .filter(|p| !held.iter().any(|h| h == *p))
                .map(|p| p.to_string())
                .collect();
        }
        roles.push(ADMINISTRATOR_ROLE.into());
    }
    let (password, temporary) = match password {
        Some(p) => (p, false),
        None => (temporary_password(d)?, true),
    };
    let name = a
        .name
        .clone()
        .unwrap_or_else(|| a.email.split('@').next().unwrap_or_default().to_string());
    let mut s = NewStaff::new(
        &a.email,
        &name,
        &password,
        d.config().default_locale.clone(),
    );
    s.roles = roles;
    s.must_change_password = temporary;
    let staff_id = harpseal::create_staff(services, &Actor::System, s, &ctx).await?;
    Ok(Created {
        staff_id,
        temporary_password: temporary.then_some(password),
        created_admin_role,
        missing_admin_permissions,
    })
}

/// `staff rename`: sets the display name of the Staff member with `email`
/// (migrates first). Refused when no Staff member has that email or the
/// name breaks the rules.
pub async fn rename_staff(d: &Deployment, email: &str, name: &str) -> Result<(), CliError> {
    d.migrate().await?;
    let ctx = RequestCtx::default();
    harpseal::rename_staff(d.services(), &Actor::System, email, name, &ctx)
        .await
        .map_err(|e| match e {
            harpseal::Error::Invalid(m) => CliError::Refused(m),
            e => CliError::Core(e),
        })
}

/// What `staff bootstrap-sql` produced.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Bootstrap {
    /// The new Staff member's `staff.id` (once the SQL has run).
    pub staff_id: String,
    /// The statements, values inlined, each ending in `;`.
    pub statements: Vec<String>,
    /// The generated temporary password, to print once.
    pub temporary_password: Option<String>,
}

impl Bootstrap {
    /// The file: a header comment, then one statement per line.
    pub fn sql(&self, email: &str) -> String {
        let mut s = format!(
            "-- harpseal staff bootstrap-sql: the first Administrator, {}.\n\
             -- Single-use: does nothing once any Staff member exists.\n\
             -- Holds a password hash: delete this file once it has run.\n",
            email.trim().to_lowercase()
        );
        for st in &self.statements {
            s.push_str(st);
            s.push('\n');
        }
        s
    }
}

impl core::fmt::Debug for Bootstrap {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Bootstrap")
            .field("staff_id", &self.staff_id)
            .field("statements", &self.statements.len())
            .finish_non_exhaustive()
    }
}

/// `staff bootstrap-sql`: the first Administrator as SQL for a database
/// this binary cannot reach. Reads no database. `password` is the resolved
/// password (`None` generates a temporary one).
pub fn bootstrap_sql(
    d: &Deployment,
    a: &BootstrapArgs,
    password: Option<String>,
) -> Result<Bootstrap, CliError> {
    let (password, temporary) = match password {
        Some(p) => (p, false),
        None => (temporary_password(d)?, true),
    };
    let name = a.name.clone().unwrap_or_else(|| {
        a.email
            .trim()
            .split('@')
            .next()
            .unwrap_or_default()
            .to_string()
    });
    let mut s = NewStaff::new(
        &a.email,
        &name,
        &password,
        d.config().default_locale.clone(),
    );
    s.must_change_password = temporary;
    let permissions: Vec<&str> = d.permissions().iter().map(|p| p.id).collect();
    let (staff_id, stmts) =
        harpseal::first_administrator(d.services(), s, &permissions, &RequestCtx::cli()).map_err(
            |e| match e {
                harpseal::Error::Invalid(m) => CliError::Refused(m),
                e => CliError::Core(e),
            },
        )?;
    let statements = stmts.iter().map(inline).collect::<Result<Vec<_>, _>>()?;
    Ok(Bootstrap {
        staff_id,
        statements,
        temporary_password: temporary.then_some(password),
    })
}

/// `st` with its `?` replaced by SQL literals, ending in `;`.
fn inline(st: &harpseal::Statement) -> Result<String, CliError> {
    let mut out = String::with_capacity(st.sql.len() + 64);
    let mut params = st.params.iter();
    let mut quoted = false;
    for c in st.sql.chars() {
        match c {
            '\'' => {
                quoted = !quoted;
                out.push(c);
            }
            '?' if !quoted => {
                let v = params
                    .next()
                    .ok_or_else(|| CliError::Refused("a statement lacks a value".into()))?;
                out.push_str(&literal(v)?);
            }
            c => out.push(c),
        }
    }
    if params.next().is_some() {
        return Err(CliError::Refused("a statement has a value too many".into()));
    }
    out.push(';');
    Ok(out)
}

/// One SQL literal; text is single-quoted with `'` doubled.
fn literal(v: &harpseal::Value) -> Result<String, CliError> {
    use harpseal::Value;
    Ok(match v {
        Value::Null => "NULL".into(),
        Value::Integer(i) => i.to_string(),
        Value::Real(f) if f.is_finite() => format!("{f:?}"),
        Value::Text(t) if !t.contains('\0') => format!("'{}'", t.replace('\'', "''")),
        Value::Blob(b) => {
            let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
            format!("X'{hex}'")
        }
        _ => return Err(CliError::Refused("a value has no SQL literal".into())),
    })
}

/// Creates `path` (refusing an existing file), readable by its owner only
/// where the platform allows, and writes `contents`.
fn write_new(path: &std::path::Path, contents: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        o.mode(0o600);
    }
    let mut f = o.open(path)?;
    f.write_all(contents.as_bytes())?;
    f.sync_all()
}

/// 24 random hex digits in groups of six.
fn temporary_password(d: &Deployment) -> Result<String, CliError> {
    let hex = d.services().random_hex(12)?;
    let groups: Vec<&str> = (0..4).map(|i| &hex[i * 6..i * 6 + 6]).collect();
    Ok(groups.join("-"))
}

/// Parses `args`, runs the command and writes its output to `out`. Reads
/// `--password-stdin` from `stdin`.
pub async fn run(
    d: &Deployment,
    args: &[String],
    stdin: &mut dyn std::io::BufRead,
    out: &mut dyn std::io::Write,
) -> Result<(), CliError> {
    let io = |e: std::io::Error| CliError::Refused(format!("output: {e}"));
    match parse(args)? {
        Command::Help => writeln!(out, "{USAGE}").map_err(io),
        Command::Migrate => writeln!(out, "{}", migrate(d).await?).map_err(io),
        Command::Backup(dir) => backup(d, &dir, out).await,
        Command::Restore {
            dir,
            force,
            drop_sessions,
        } => restore(d, &dir, force, drop_sessions, out).await,
        Command::RenameStaff { email, name } => {
            rename_staff(d, &email, &name).await?;
            let email = email.trim().to_lowercase();
            writeln!(out, "renamed staff {email} to {}", name.trim()).map_err(io)
        }
        Command::BootstrapSql(a) => {
            let password = match &a.password {
                PasswordSource::Stdin => {
                    let mut line = String::new();
                    stdin.read_line(&mut line).map_err(io)?;
                    Some(line.trim_end_matches(['\r', '\n']).to_string())
                }
                _ => None,
            };
            let b = bootstrap_sql(d, &a, password)?;
            write_new(&a.out, &b.sql(&a.email))
                .map_err(|e| CliError::Refused(format!("{}: {e}", a.out.display())))?;
            let email = a.email.trim().to_lowercase();
            writeln!(
                out,
                "wrote {} (first Administrator {email}, staff id {}); run it once with\n  \
                 npx wrangler@4 d1 execute <database> --remote --file {}\n\
                 then delete the file. It does nothing if any Staff member already exists: \
                 check with\n  npx wrangler@4 d1 execute <database> --remote --command \
                 \"SELECT email FROM staff\"",
                a.out.display(),
                b.staff_id,
                a.out.display()
            )
            .map_err(io)?;
            if let Some(p) = b.temporary_password {
                writeln!(
                    out,
                    "temporary password (shown once, change it at first sign-in): {p}"
                )
                .map_err(io)?;
            }
            Ok(())
        }
        Command::CreateStaff(a) => {
            let password = match &a.password {
                PasswordSource::Given(p) => Some(p.clone()),
                PasswordSource::Generate => None,
                PasswordSource::Stdin => {
                    let mut line = String::new();
                    stdin.read_line(&mut line).map_err(io)?;
                    Some(line.trim_end_matches(['\r', '\n']).to_string())
                }
            };
            let c = create_staff(d, &a, password).await?;
            writeln!(out, "created staff {} ({})", a.email.trim(), c.staff_id).map_err(io)?;
            if c.created_admin_role {
                writeln!(out, "created role {ADMINISTRATOR_ROLE}").map_err(io)?;
            }
            if !c.missing_admin_permissions.is_empty() {
                writeln!(
                    out,
                    "warning: role {ADMINISTRATOR_ROLE} comes from [roles] in deployment.toml and \
                     lacks: {} (add them there; the TOML wins)",
                    c.missing_admin_permissions.join(", ")
                )
                .map_err(io)?;
            }
            if let Some(p) = c.temporary_password {
                writeln!(
                    out,
                    "temporary password (shown once, change it at first sign-in): {p}"
                )
                .map_err(io)?;
            }
            Ok(())
        }
    }
}
