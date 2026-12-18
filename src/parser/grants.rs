//! The `os/` grant entries of the `app` and `orbital` brackets (`docs/Almadar_Sandbox.md` Contracts §3) and
//! the app's `deployment` map. One value grammar serves both brackets.

use super::*;
use orbital_core_base::os_grants::{
    AnchoredExec, AnchoredFsGrant, AnchoredNetGrant, CredentialKind, DesktopKind, DevGrant, DevKind, FsGrant, FsMode, GrantAnchor,
    FfiGrant, GpuGrant, GpuKind, KernelGrant, KernelKind, KvMode, MemGrant, MemKind, NetGrant, NetKind, NetPart, OsGrants, ProcGrant, ProcKind, SchedGrant, SchedKind, StdioKind, SysKind,
    gpu_target, parse_ffi_signature, proc_target, sched_target, clock_target, ClockGrant, ClockKind,
};

pub(crate) const GRANT_KEYS: &[&str] =
    &["fs", "exec", "net", "env", "stdio", "sys", "desktop", "kv", "dev", "mem", "kernel", "ffi", "gpu", "proc", "sched", "clock", "credentials"];

const ENTRY_INVALID: &str = "ORB_OS_GRANT_ENTRY_INVALID";

const ANCHOR_WORDS: &[&str] = &["exe", "exe-dir", "cwd", "env"];

fn words<T: Copy>(table: &[T], name: impl Fn(T) -> &'static str) -> Vec<&'static str> {
    table.iter().map(|k| name(*k)).collect()
}

impl Parser {
    /// The value of one grant key (`fs`, `exec`, `net`, `env`, `stdio`, `sys`, `desktop`) into `grants`; the
    /// `:` is already consumed.
    pub(crate) fn parse_grant_value(
        &mut self,
        key: &str,
        grants: &mut OsGrants,
    ) -> Result<(), ParseError> {
        match key {
            "fs" => self.parse_fs_grants(grants)?,
            "net" => self.parse_net_grants(grants)?,
            "exec" => self.parse_exec_grants(grants)?,
            "env" => grants.env = self.parse_string_items(key)?,
            "stdio" => grants.stdio = self.parse_grant_words(key, StdioKind::ALL, |k| k.name())?,
            "sys" => grants.sys = self.parse_grant_words(key, SysKind::ALL, |k| k.name())?,
            "desktop" => {
                grants.desktop = self.parse_grant_words(key, DesktopKind::ALL, |k| k.name())?
            }
            "credentials" => {
                grants.credentials = self.parse_grant_words(key, CredentialKind::ALL, |k| k.name())?
            }
            "kv" => self.parse_kv_grants(grants)?,
            "dev" => self.parse_dev_grants(grants)?,
            "mem" => self.parse_mem_grants(grants)?,
            "kernel" => self.parse_kernel_grants(grants)?,
            "ffi" => self.parse_ffi_grants(grants)?,
            "gpu" => self.parse_gpu_grants(grants)?,
            "proc" => self.parse_proc_grants(grants)?,
            "sched" => self.parse_sched_grants(grants)?,
            "clock" => self.parse_clock_grants(grants)?,
            _ => unreachable!("GRANT_KEYS covers every key"),
        }
        Ok(())
    }

    /// Whether the next token is an anchor word (`exe`, `exe-dir`, `cwd`, `env`), in any installed language.
    pub(crate) fn at_anchor(&self) -> bool {
        match self.peek() {
            TokenKind::Identifier(raw) => {
                let canon = self.lang.canon_any(raw).unwrap_or(raw.as_str());
                ANCHOR_WORDS.contains(&canon)
            }
            _ => false,
        }
    }

    /// `env NAME` when the next tokens are the env anchor word and a name; nothing consumed otherwise.
    pub(crate) fn take_env_anchor(&mut self) -> Result<Option<String>, ParseError> {
        let TokenKind::Identifier(raw) = self.peek() else {
            return Ok(None);
        };
        if self.lang.canon_any(raw).unwrap_or(raw.as_str()) != "env"
            || !matches!(self.peek_n(1), TokenKind::Identifier(_))
        {
            return Ok(None);
        }
        match self.parse_anchor("config")? {
            GrantAnchor::Env(name) => Ok(Some(name)),
            _ => unreachable!("the word was checked to be env"),
        }
    }

    /// `exe`, `exe-dir`, `cwd` or `env NAME`.
    fn parse_anchor(&mut self, key: &str) -> Result<GrantAnchor, ParseError> {
        Ok(
            match self.parse_option_word(key, ENTRY_INVALID, ANCHOR_WORDS)? {
                "exe" => GrantAnchor::Exe,
                "exe-dir" => GrantAnchor::ExeDir,
                "cwd" => GrantAnchor::Cwd,
                _ => GrantAnchor::Env(self.expect_ident()?),
            },
        )
    }

    /// `[word, …]` or one bare word.
    fn parse_grant_words_or_word<T: Copy>(
        &mut self,
        key: &str,
        table: &[T],
        name: impl Fn(T) -> &'static str + Copy,
    ) -> Result<Vec<T>, ParseError> {
        if matches!(self.peek(), TokenKind::LBracket) {
            self.parse_grant_words(key, table, name)
        } else {
            Ok(vec![self.parse_grant_word(key, table, name)?])
        }
    }

    /// `{ "glob": [modes], anchor: "glob": [modes], … }`.
    fn parse_fs_grants(&mut self, grants: &mut OsGrants) -> Result<(), ParseError> {
        self.expect_kind(&TokenKind::LBrace, "{")?;
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBrace) {
                self.advance();
                return Ok(());
            }
            if self.at_anchor() {
                let anchor = self.parse_anchor("fs")?;
                self.expect_kind(&TokenKind::Colon, "':' after a grant anchor")?;
                let glob = self.parse_option_string("fs")?;
                self.expect_kind(&TokenKind::Colon, "':' after a grant target")?;
                let modes = self.parse_grant_words("fs", FsMode::ALL, |k| k.name())?;
                grants.anchored.fs.push(AnchoredFsGrant {
                    anchor,
                    glob,
                    modes,
                });
            } else {
                let glob = self.parse_option_string("fs")?;
                self.expect_kind(&TokenKind::Colon, "':' after a grant target")?;
                let modes = self.parse_grant_words("fs", FsMode::ALL, |k| k.name())?;
                grants.fs.push(FsGrant { glob, modes });
            }
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }

    /// `{ store: [read, write], "store-glob*": [read], … }`.
    /// `dev: { "mmio:<base>+<length>": [read, write], "irq:<line>": [wait, ack] }`.
    fn parse_dev_grants(&mut self, grants: &mut OsGrants) -> Result<(), ParseError> {
        self.expect_kind(&TokenKind::LBrace, "{")?;
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBrace) {
                self.advance();
                return Ok(());
            }
            let span = self.peek_span();
            let TokenKind::String(target) = self.peek().clone() else {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "dev".to_string(),
                    message: "a device target is a string: `\"mmio:0x09000000+0x1000\"` or `\"irq:33\"`".to_string(),
                    span,
                });
            };
            self.advance();
            if grants.dev.iter().any(|g| g.target == target) {
                return Err(ParseError::DuplicateOption { key: target, context: "dev", span });
            }
            self.expect_kind(&TokenKind::Colon, "':' after a grant target")?;
            let kinds = self.parse_grant_words("dev", DevKind::ALL, |k| k.name())?;
            grants.dev.push(DevGrant { target, kinds });
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }

    /// `kernel: { "apply:<operator or ns/*>": [call], "queue": [reorder], "introspect": [read], "guest": [spawn] }`.
    fn parse_kernel_grants(&mut self, grants: &mut OsGrants) -> Result<(), ParseError> {
        self.expect_kind(&TokenKind::LBrace, "{")?;
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBrace) {
                self.advance();
                return Ok(());
            }
            let span = self.peek_span();
            let TokenKind::String(target) = self.peek().clone() else {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "kernel".to_string(),
                    message: "a kernel target is a string: `\"apply:math/*\"`, `\"queue\"`, `\"introspect\"` or `\"guest\"`".to_string(),
                    span,
                });
            };
            self.advance();
            if grants.kernel.iter().any(|g| g.target == target) {
                return Err(ParseError::DuplicateOption { key: target, context: "kernel", span });
            }
            self.expect_kind(&TokenKind::Colon, "':' after a grant target")?;
            let kinds = self.parse_grant_words("kernel", KernelKind::ALL, |k| k.name())?;
            grants.kernel.push(KernelGrant { target, kinds });
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }

    /// `ffi: { "<library>": { <symbol>: "<signature>", … } }`; a symbol is a bare identifier or a string, a signature is
    /// checked against the closed C-signature grammar here.
    fn parse_ffi_grants(&mut self, grants: &mut OsGrants) -> Result<(), ParseError> {
        let invalid = |message: String, span| ParseError::InvalidOptionValue { code: ENTRY_INVALID, key: "ffi".to_string(), message, span };
        self.expect_kind(&TokenKind::LBrace, "{")?;
        let mut libraries: Vec<String> = Vec::new();
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBrace) {
                self.advance();
                return Ok(());
            }
            let span = self.peek_span();
            let TokenKind::String(library) = self.peek().clone() else {
                return Err(invalid("a foreign library is a string, passed to the loader verbatim: `\"/usr/lib/libm.so\": { cos: \"(f64) -> f64\" }`".to_string(), span));
            };
            self.advance();
            if libraries.contains(&library) {
                return Err(ParseError::DuplicateOption { key: library, context: "ffi", span });
            }
            libraries.push(library.clone());
            self.expect_kind(&TokenKind::Colon, "':' after a library")?;
            self.expect_kind(&TokenKind::LBrace, "{")?;
            let mut symbols: Vec<String> = Vec::new();
            loop {
                self.skip_newlines();
                if matches!(self.peek(), TokenKind::RBrace) {
                    self.advance();
                    break;
                }
                let span = self.peek_span();
                let symbol = match self.peek().clone() {
                    TokenKind::String(s) => {
                        self.advance();
                        s
                    }
                    _ => self.expect_ident()?,
                };
                if symbols.contains(&symbol) {
                    return Err(ParseError::DuplicateOption { key: symbol, context: "ffi", span });
                }
                self.expect_kind(&TokenKind::Colon, "':' after a symbol")?;
                let sig_span = self.peek_span();
                let TokenKind::String(signature) = self.peek().clone() else {
                    return Err(invalid(format!("the signature of `{symbol}` is a string: `\"(f64) -> f64\"`"), sig_span));
                };
                self.advance();
                if let Err(reason) = parse_ffi_signature(&signature) {
                    return Err(invalid(format!("`{symbol}`: {reason}"), sig_span));
                }
                symbols.push(symbol.clone());
                grants.ffi.push(FfiGrant { library: library.clone(), symbol, signature });
                self.skip_newlines();
                if matches!(self.peek(), TokenKind::Comma) {
                    self.advance();
                }
            }
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }

    /// `mem: { "arena:<maxBytes>": [create, free], "shared:<maxBytes>": [create, atomic] }`.
    fn parse_mem_grants(&mut self, grants: &mut OsGrants) -> Result<(), ParseError> {
        self.expect_kind(&TokenKind::LBrace, "{")?;
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBrace) {
                self.advance();
                return Ok(());
            }
            let span = self.peek_span();
            let TokenKind::String(target) = self.peek().clone() else {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "mem".to_string(),
                    message: "a memory target is a string: `\"arena:1048576\"`".to_string(),
                    span,
                });
            };
            self.advance();
            if grants.mem.iter().any(|g| g.target == target) {
                return Err(ParseError::DuplicateOption { key: target, context: "mem", span });
            }
            self.expect_kind(&TokenKind::Colon, "':' after a grant target")?;
            let kinds = self.parse_grant_words("mem", MemKind::ALL, |k| k.name())?;
            grants.mem.push(MemGrant { target, kinds });
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }

    /// `gpu: { "device:<maxBytes>": [open, compute, render, readback] }`.
    /// `proc: { "introspect": [read], "lifecycle": [create, drop], "mailbox": [post, take, hold, release, monitor] }`.
    fn parse_proc_grants(&mut self, grants: &mut OsGrants) -> Result<(), ParseError> {
        self.expect_kind(&TokenKind::LBrace, "{")?;
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBrace) {
                self.advance();
                return Ok(());
            }
            let span = self.peek_span();
            let TokenKind::String(target) = self.peek().clone() else {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "proc".to_string(),
                    message: "a proc target is a string: `\"introspect\"`, `\"lifecycle\"` or `\"mailbox\"`".to_string(),
                    span,
                });
            };
            self.advance();
            if proc_target(&target).is_none() {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "proc".to_string(),
                    message: format!("`{target}` is not a proc target; write `\"introspect\"`, `\"lifecycle\"` or `\"mailbox\"`"),
                    span,
                });
            }
            if grants.proc.iter().any(|g| g.target == target) {
                return Err(ParseError::DuplicateOption { key: target, context: "proc", span });
            }
            self.expect_kind(&TokenKind::Colon, "':' after a grant target")?;
            let kinds_span = self.peek_span();
            let kinds = self.parse_grant_words("proc", ProcKind::ALL, |k| k.name())?;
            if kinds.is_empty() {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "proc".to_string(),
                    message: format!("`{target}` lists no kinds; name `read`, `create`, `drop`, `post`, `take`, `hold`, `release` or `monitor`"),
                    span: kinds_span,
                });
            }
            if let (Some(owner), Some(kind)) = (proc_target(&target), kinds.iter().find(|kind| Some(kind.target()) != proc_target(&target))) {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "proc".to_string(),
                    message: format!("`{target}` ({}) does not grant `{}`; it is a `{}` kind", owner.name(), kind.name(), kind.target().name()),
                    span: kinds_span,
                });
            }
            grants.proc.push(ProcGrant { target, kinds });
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }

    /// `sched: { "introspect": [read], "queue": [push, take, steal, park, unpark] }`.
    fn parse_sched_grants(&mut self, grants: &mut OsGrants) -> Result<(), ParseError> {
        self.expect_kind(&TokenKind::LBrace, "{")?;
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBrace) {
                self.advance();
                return Ok(());
            }
            let span = self.peek_span();
            let TokenKind::String(target) = self.peek().clone() else {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "sched".to_string(),
                    message: "a sched target is a string: `\"introspect\"` or `\"queue\"`".to_string(),
                    span,
                });
            };
            self.advance();
            if sched_target(&target).is_none() {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "sched".to_string(),
                    message: format!("`{target}` is not a sched target; write `\"introspect\"` or `\"queue\"`"),
                    span,
                });
            }
            if grants.sched.iter().any(|g| g.target == target) {
                return Err(ParseError::DuplicateOption { key: target, context: "sched", span });
            }
            self.expect_kind(&TokenKind::Colon, "':' after a grant target")?;
            let kinds_span = self.peek_span();
            let kinds = self.parse_grant_words("sched", SchedKind::ALL, |k| k.name())?;
            if kinds.is_empty() {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "sched".to_string(),
                    message: format!("`{target}` lists no kinds; name `read`, `push`, `take`, `steal`, `park` or `unpark`"),
                    span: kinds_span,
                });
            }
            if let (Some(owner), Some(kind)) = (sched_target(&target), kinds.iter().find(|kind| Some(kind.target()) != sched_target(&target))) {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "sched".to_string(),
                    message: format!("`{target}` ({}) does not grant `{}`; it is a `{}` kind", owner.name(), kind.name(), kind.target().name()),
                    span: kinds_span,
                });
            }
            grants.sched.push(SchedGrant { target, kinds });
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }

    /// `clock: { "introspect": [read], "deadline": [arm, cancel] }`.
    fn parse_clock_grants(&mut self, grants: &mut OsGrants) -> Result<(), ParseError> {
        self.expect_kind(&TokenKind::LBrace, "{")?;
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBrace) {
                self.advance();
                return Ok(());
            }
            let span = self.peek_span();
            let TokenKind::String(target) = self.peek().clone() else {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "clock".to_string(),
                    message: "a clock target is a string: `\"introspect\"` or `\"deadline\"`".to_string(),
                    span,
                });
            };
            self.advance();
            if clock_target(&target).is_none() {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "clock".to_string(),
                    message: format!("`{target}` is not a clock target; write `\"introspect\"` or `\"deadline\"`"),
                    span,
                });
            }
            if grants.clock.iter().any(|g| g.target == target) {
                return Err(ParseError::DuplicateOption { key: target, context: "clock", span });
            }
            self.expect_kind(&TokenKind::Colon, "':' after a grant target")?;
            let kinds_span = self.peek_span();
            let kinds = self.parse_grant_words("clock", ClockKind::ALL, |k| k.name())?;
            if kinds.is_empty() {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "clock".to_string(),
                    message: format!("`{target}` lists no kinds; name `read`, `arm` or `cancel`"),
                    span: kinds_span,
                });
            }
            if let (Some(owner), Some(kind)) = (clock_target(&target), kinds.iter().find(|kind| Some(kind.target()) != clock_target(&target))) {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "clock".to_string(),
                    message: format!("`{target}` ({}) does not grant `{}`; it is a `{}` kind", owner.name(), kind.name(), kind.target().name()),
                    span: kinds_span,
                });
            }
            grants.clock.push(ClockGrant { target, kinds });
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }

    fn parse_gpu_grants(&mut self, grants: &mut OsGrants) -> Result<(), ParseError> {
        self.expect_kind(&TokenKind::LBrace, "{")?;
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBrace) {
                self.advance();
                return Ok(());
            }
            let span = self.peek_span();
            let TokenKind::String(target) = self.peek().clone() else {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "gpu".to_string(),
                    message: "a gpu target is a string: `\"device:268435456\"`".to_string(),
                    span,
                });
            };
            self.advance();
            if gpu_target(&target).is_none() {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "gpu".to_string(),
                    message: format!("`{target}` is not a gpu target; write `\"device:<maxBytes>\"` with a positive byte count"),
                    span,
                });
            }
            if grants.gpu.iter().any(|g| g.target == target) {
                return Err(ParseError::DuplicateOption { key: target, context: "gpu", span });
            }
            self.expect_kind(&TokenKind::Colon, "':' after a grant target")?;
            let kinds_span = self.peek_span();
            let kinds = self.parse_grant_words("gpu", GpuKind::ALL, |k| k.name())?;
            if kinds.is_empty() {
                return Err(ParseError::InvalidOptionValue {
                    code: ENTRY_INVALID,
                    key: "gpu".to_string(),
                    message: format!("`{target}` lists no kinds; name at least one of open, compute, render, readback"),
                    span: kinds_span,
                });
            }
            grants.gpu.push(GpuGrant { target, kinds });
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }

    fn parse_kv_grants(&mut self, grants: &mut OsGrants) -> Result<(), ParseError> {
        self.expect_kind(&TokenKind::LBrace, "{")?;
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBrace) {
                self.advance();
                return Ok(());
            }
            let span = self.peek_span();
            let store = match self.peek().clone() {
                TokenKind::String(s) => {
                    self.advance();
                    s
                }
                _ => self.expect_ident()?,
            };
            if grants.kv.contains_key(&store) {
                return Err(ParseError::DuplicateOption {
                    key: store,
                    context: "kv",
                    span,
                });
            }
            self.expect_kind(&TokenKind::Colon, "':' after a grant target")?;
            let modes = self.parse_grant_words("kv", KvMode::ALL, |k| k.name())?;
            grants.kv.insert(store, modes);
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }

    /// `["cmd", env NAME, exe-dir "cmd", …]`.
    fn parse_exec_grants(&mut self, grants: &mut OsGrants) -> Result<(), ParseError> {
        self.expect_kind(&TokenKind::LBracket, "[")?;
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBracket) {
                self.advance();
                return Ok(());
            }
            if self.at_anchor() {
                let anchor = self.parse_anchor("exec")?;
                let path = match self.peek().clone() {
                    TokenKind::String(path) => {
                        self.advance();
                        Some(path)
                    }
                    _ => None,
                };
                grants.anchored.exec.push(AnchoredExec { anchor, path });
            } else {
                grants.exec.push(self.parse_option_string("exec")?);
            }
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }

    /// One half of an anchored net target: `env NAME`, a quoted host or a port number.
    fn parse_net_part(&mut self) -> Result<NetPart, ParseError> {
        if self.at_anchor() {
            return Ok(NetPart::Anchor(self.parse_anchor("net")?));
        }
        match self.peek().clone() {
            TokenKind::Integer(n) => {
                self.advance();
                Ok(NetPart::Literal(n.to_string()))
            }
            _ => Ok(NetPart::Literal(self.parse_option_string("net")?)),
        }
    }

    /// `{ "host:port": [kinds], env HOST, env PORT: [kinds], "0.0.0.0", env PORT: listen, … }`.
    fn parse_net_grants(&mut self, grants: &mut OsGrants) -> Result<(), ParseError> {
        self.expect_kind(&TokenKind::LBrace, "{")?;
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBrace) {
                self.advance();
                return Ok(());
            }
            let first = self.parse_net_part()?;
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
                self.skip_newlines();
                let port = self.parse_net_part()?;
                self.expect_kind(&TokenKind::Colon, "':' after a grant target")?;
                let kinds = self.parse_grant_words_or_word("net", NetKind::ALL, |k| k.name())?;
                grants.anchored.net.push(AnchoredNetGrant {
                    host: first,
                    port,
                    kinds,
                });
            } else {
                let NetPart::Literal(target) = first else {
                    return Err(ParseError::InvalidOptionValue {
                        code: ENTRY_INVALID,
                        key: "net".to_string(),
                        message: "an anchored net target names its host and port: `env HOST, env PORT: [listen]`".to_string(),
                        span: self.peek_span(),
                    });
                };
                self.expect_kind(&TokenKind::Colon, "':' after a grant target")?;
                let kinds = self.parse_grant_words_or_word("net", NetKind::ALL, |k| k.name())?;
                grants.net.push(NetGrant { target, kinds });
            }
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }

    /// One word of a closed set, spelled in any installed language.
    fn parse_grant_word<T: Copy>(
        &mut self,
        key: &str,
        table: &[T],
        name: impl Fn(T) -> &'static str + Copy,
    ) -> Result<T, ParseError> {
        let span = self.peek_span();
        let allowed = words(table, name);
        let chosen = self.parse_option_word(key, ENTRY_INVALID, &allowed)?;
        table
            .iter()
            .copied()
            .find(|k| name(*k) == chosen)
            .ok_or(ParseError::InvalidOptionValue {
                code: ENTRY_INVALID,
                key: key.to_string(),
                message: format!("`{chosen}` is not one of {}", allowed.join(" | ")),
                span,
            })
    }

    /// `[read, write]` — a list of words of one closed set.
    fn parse_grant_words<T: Copy>(
        &mut self,
        key: &str,
        table: &[T],
        name: impl Fn(T) -> &'static str + Copy,
    ) -> Result<Vec<T>, ParseError> {
        self.expect_kind(&TokenKind::LBracket, "[")?;
        let mut out = Vec::new();
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBracket) {
                self.advance();
                return Ok(out);
            }
            out.push(self.parse_grant_word(key, table, name)?);
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }

    /// `{ unit: [Orbital, …], … }` — the `deployment` value, units in source order.
    pub(crate) fn parse_deployment(&mut self) -> Result<Vec<(String, Vec<String>)>, ParseError> {
        self.expect_kind(&TokenKind::LBrace, "{")?;
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        loop {
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::RBrace) {
                self.advance();
                return Ok(out);
            }
            let span = self.peek_span();
            let unit = match self.peek().clone() {
                TokenKind::String(s) => {
                    self.advance();
                    s
                }
                _ => self.expect_ident()?,
            };
            if out.iter().any(|(u, _)| *u == unit) {
                return Err(ParseError::DuplicateOption {
                    key: unit,
                    context: "deployment",
                    span,
                });
            }
            self.expect_kind(&TokenKind::Colon, "':' after a deployment unit")?;
            self.expect_kind(&TokenKind::LBracket, "[")?;
            let mut orbitals = Vec::new();
            loop {
                self.skip_newlines();
                if matches!(self.peek(), TokenKind::RBracket) {
                    self.advance();
                    break;
                }
                orbitals.push(self.expect_ident()?);
                self.skip_newlines();
                if matches!(self.peek(), TokenKind::Comma) {
                    self.advance();
                }
            }
            out.push((unit, orbitals));
            self.skip_newlines();
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{format_program, parse_str};
    use orbital_core_base::os_grants::{
        AnchoredExec, AnchoredFsGrant, AnchoredNetGrant, FsGrant, FsMode, GrantAnchor, NetKind,
        NetPart,
    };

    #[test]
    fn a_mem_grant_lowers_into_the_typed_record_and_round_trips() {
        use orbital_core_base::os_grants::{MemGrant, MemKind};
        let source = "app x [\n  version: \"1.0.0\",\n  mem: { \"arena:4096\": [create, free] }\n]\norbital O {\n  entity E {\n    id : string!\n  }\n}\n";
        let program = parse_str(source).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            program.app.os_grants.mem,
            [MemGrant { target: "arena:4096".into(), kinds: vec![MemKind::Create, MemKind::Free] }]
        );
        assert!(program.app.os_grants.dev.is_empty(), "control: no dev grant");
        let formatted = format_program(&program);
        assert!(formatted.contains(r#"mem: { "arena:4096": [create, free] }"#), "{formatted}");
        assert_eq!(parse_str(&formatted).unwrap().app.os_grants.mem, program.app.os_grants.mem);
        assert!(parse_str(&source.replace("[create, free]", "[create, grow]")).is_err(), "edge: an unknown kind");
        assert!(parse_str(&source.replace("\"arena:4096\": [create, free]", "\"arena:4096\": [create], \"arena:4096\": [free]")).is_err(), "edge: a target named twice");
    }

    #[test]
    fn a_gpu_grant_lowers_into_the_typed_record_and_round_trips() {
        use orbital_core_base::os_grants::{GpuGrant, GpuKind};
        let source = "app x [\n  version: \"1.0.0\",\n  gpu: { \"device:4096\": [open, compute, render, readback] }\n]\norbital O {\n  entity E {\n    id : string!\n  }\n}\n";
        let program = parse_str(source).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            program.app.os_grants.gpu,
            [GpuGrant { target: "device:4096".into(), kinds: vec![GpuKind::Open, GpuKind::Compute, GpuKind::Render, GpuKind::Readback] }]
        );
        assert!(program.app.os_grants.mem.is_empty(), "control: no mem grant");
        let formatted = format_program(&program);
        assert!(formatted.contains(r#"gpu: { "device:4096": [open, compute, render, readback] }"#), "{formatted}");
        assert_eq!(parse_str(&formatted).unwrap().app.os_grants.gpu, program.app.os_grants.gpu);
    }

    #[test]
    fn a_gpu_grant_with_two_targets_keeps_both_and_rejects_a_repeat() {
        let source = "app x [\n  version: \"1.0.0\",\n  gpu: { \"device:4096\": [open], \"device:8192\": [compute] }\n]\norbital O {\n  entity E {\n    id : string!\n  }\n}\n";
        let program = parse_str(source).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(program.app.os_grants.gpu.len(), 2);
        assert!(parse_str(&source.replace("device:8192", "device:4096")).is_err(), "edge: a target named twice");
    }

    #[test]
    fn a_proc_grant_lists_each_kind_only_under_its_own_target() {
        let source = "app x [\n  version: \"1.0.0\",\n  proc: { \"lifecycle\": [create, drop], \"mailbox\": [post, take, hold, release, monitor], \"introspect\": [read] }\n]\norbital O {\n  entity E {\n    id : string!\n  }\n}\n";
        let program = parse_str(source).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(program.app.os_grants.proc.len(), 3);
        for (from, to) in [("[create, drop]", "[create, post]"), ("[read]", "[create]"), ("\"mailbox\"", "\"queue\""), ("[post, take, hold, release, monitor]", "[]")] {
            assert!(parse_str(&source.replace(from, to)).is_err(), "edge: {to}");
        }
    }

    #[test]
    fn a_clock_grant_lists_each_kind_only_under_its_own_target() {
        let source = "app x [\n  version: \"1.0.0\",\n  clock: { \"deadline\": [arm, cancel], \"introspect\": [read] }\n]\norbital O {\n  entity E {\n    id : string!\n  }\n}\n";
        let program = parse_str(source).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(program.app.os_grants.clock.len(), 2);
        for (from, to) in [("[arm, cancel]", "[arm, read]"), ("[read]", "[arm]"), ("\"deadline\"", "\"mailbox\""), ("[arm, cancel]", "[]")] {
            assert!(parse_str(&source.replace(from, to)).is_err(), "edge: {to}");
        }
    }

    #[test]
    fn a_sched_grant_lists_each_kind_only_under_its_own_target() {
        let source = "app x [\n  version: \"1.0.0\",\n  sched: { \"queue\": [push, take, steal, park, unpark], \"introspect\": [read] }\n]\norbital O {\n  entity E {\n    id : string!\n  }\n}\n";
        let program = parse_str(source).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(program.app.os_grants.sched.len(), 2);
        for (from, to) in [("[push, take, steal, park, unpark]", "[push, read]"), ("[read]", "[push]"), ("\"queue\"", "\"mailbox\""), ("[push, take, steal, park, unpark]", "[]")] {
            assert!(parse_str(&source.replace(from, to)).is_err(), "edge: {to}");
        }
    }

    #[test]
    fn a_malformed_gpu_grant_is_an_author_time_error() {
        let source = "app x [\n  version: \"1.0.0\",\n  gpu: { \"device:4096\": [open] }\n]\norbital O {\n  entity E {\n    id : string!\n  }\n}\n";
        assert!(parse_str(source).is_ok(), "control");
        for (from, to) in [("device:4096", "buffer:4096"), ("device:4096", "device:0"), ("device:4096", "device:"), ("[open]", "[present]"), ("[open]", "[]")] {
            assert!(parse_str(&source.replace(from, to)).is_err(), "edge: {to}");
        }
        assert!(parse_str(&source.replace("\"device:4096\"", "device")).is_err(), "edge: an unquoted target");
    }

    #[test]
    fn a_kernel_grant_lowers_into_the_typed_record_and_round_trips() {
        use orbital_core_base::os_grants::{KernelGrant, KernelKind};
        let source = "app x [\n  version: \"1.0.0\",\n  kernel: { \"apply:math/*\": [call], \"queue\": [reorder] }\n]\norbital O {\n  entity E {\n    id : string!\n  }\n}\n";
        let program = parse_str(source).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            program.app.os_grants.kernel,
            [
                KernelGrant { target: "apply:math/*".into(), kinds: vec![KernelKind::Call] },
                KernelGrant { target: "queue".into(), kinds: vec![KernelKind::Reorder] },
            ]
        );
        let json = serde_json::to_value(&program.app.os_grants).expect("grants");
        assert_eq!(json["kernel"][0]["target"], "apply:math/*");
        assert!(program.app.os_grants.mem.is_empty(), "control: no mem grant");
        let formatted = format_program(&program);
        assert!(formatted.contains(r#"kernel: { "apply:math/*": [call], "queue": [reorder] }"#), "{formatted}");
        assert_eq!(parse_str(&formatted).unwrap().app.os_grants.kernel, program.app.os_grants.kernel);
        assert!(parse_str(&source.replace("[reorder]", "[shuffle]")).is_err(), "edge: an unknown kind");
        assert!(parse_str(&source.replace("\"queue\": [reorder]", "\"queue\": [reorder], \"queue\": [reorder]")).is_err(), "edge: a target named twice");
        assert!(parse_str(&source.replace("\"queue\"", "queue")).is_err(), "edge: an unquoted target");
    }

    #[test]
    fn an_ffi_grant_lowers_into_typed_entries_and_round_trips() {
        use orbital_core_base::os_grants::FfiGrant;
        let source = "app x [\n  version: \"1.0.0\",\n  ffi: { \"/usr/lib/libSystem.B.dylib\": { cos: \"(f64) -> f64\", \"bzero\": \"(mutptr, u64) -> void\" } }\n]\norbital O {\n  entity E {\n    id : string!\n  }\n}\n";
        let program = parse_str(source).unwrap_or_else(|e| panic!("{e}"));
        let entry = |symbol: &str, signature: &str| FfiGrant {
            library: "/usr/lib/libSystem.B.dylib".into(),
            symbol: symbol.into(),
            signature: signature.into(),
        };
        assert_eq!(program.app.os_grants.ffi, [entry("cos", "(f64) -> f64"), entry("bzero", "(mutptr, u64) -> void")]);
        let json = serde_json::to_value(&program.app.os_grants).expect("grants");
        assert_eq!(json["ffi"][1]["symbol"], "bzero");
        assert!(program.app.os_grants.kernel.is_empty(), "control: no kernel grant");
        let formatted = format_program(&program);
        assert!(
            formatted.contains(r#"ffi: { "/usr/lib/libSystem.B.dylib": { "cos": "(f64) -> f64", "bzero": "(mutptr, u64) -> void" } }"#),
            "{formatted}"
        );
        assert_eq!(parse_str(&formatted).unwrap().app.os_grants.ffi, program.app.os_grants.ffi);
    }

    #[test]
    fn a_malformed_ffi_grant_is_an_author_time_error() {
        let source = "app x [\n  version: \"1.0.0\",\n  ffi: { \"/lib/libm.so\": { cos: \"(f64) -> f64\" } }\n]\norbital O {\n  entity E {\n    id : string!\n  }\n}\n";
        assert!(parse_str(source).is_ok(), "control");
        let bad = parse_str(&source.replace("(f64) -> f64", "(f64) -> ptr")).expect_err("a pointer return");
        let message = bad.to_string();
        assert!(message.contains("cos") && message.contains("ptr"), "{message}");
        assert!(parse_str(&source.replace("(f64) -> f64", "(f65) -> f64")).is_err(), "edge: an unknown type");
        assert!(parse_str(&source.replace("\"(f64) -> f64\"", "42")).is_err(), "edge: a signature that is not a string");
        assert!(parse_str(&source.replace("cos: \"(f64) -> f64\"", "cos: \"(f64) -> f64\", cos: \"(f64) -> f64\"")).is_err(), "edge: a symbol named twice");
        assert!(parse_str(&source.replace("{ cos: \"(f64) -> f64\" } }", "{ cos: \"(f64) -> f64\" }, \"/lib/libm.so\": { sin: \"(f64) -> f64\" } }")).is_err(), "edge: a library named twice");
        assert!(parse_str(&source.replace("\"/lib/libm.so\"", "libm")).is_err(), "edge: an unquoted library");
    }

    const ANCHORED: &str = "app a [\n  version: \"1.0.0\",\n  exec: [env ORB_BUN_PATH, exe-dir \"bun\", \"bun\"],\n  fs: { \"/data/**\": [read], exe-dir: \"agent/**\": [read], env ORB_AGENT_DIR: \"**\": [read], cwd: \"docs/**\": [read, meta] },\n  net: { \"db:5432\": [tcp], env HOST, env PORT: listen, \"0.0.0.0\", env PORT: [listen] }\n]\norbital O {\n  entity E {\n    id : string!\n  }\n}\n";

    #[test]
    fn anchored_grants_parse_into_the_typed_record_beside_the_plain_ones() {
        let program = parse_str(ANCHORED).unwrap_or_else(|e| panic!("{e}"));
        let g = &program.app.os_grants;
        assert_eq!(g.exec, ["bun"]);
        assert_eq!(
            g.anchored.exec,
            [
                AnchoredExec {
                    anchor: GrantAnchor::Env("ORB_BUN_PATH".into()),
                    path: None
                },
                AnchoredExec {
                    anchor: GrantAnchor::ExeDir,
                    path: Some("bun".into())
                },
            ]
        );
        assert_eq!(
            g.fs,
            [FsGrant {
                glob: "/data/**".into(),
                modes: vec![FsMode::Read]
            }],
            "control: a quoted glob stays plain"
        );
        assert_eq!(
            g.anchored.fs,
            [
                AnchoredFsGrant {
                    anchor: GrantAnchor::ExeDir,
                    glob: "agent/**".into(),
                    modes: vec![FsMode::Read]
                },
                AnchoredFsGrant {
                    anchor: GrantAnchor::Env("ORB_AGENT_DIR".into()),
                    glob: "**".into(),
                    modes: vec![FsMode::Read]
                },
                AnchoredFsGrant {
                    anchor: GrantAnchor::Cwd,
                    glob: "docs/**".into(),
                    modes: vec![FsMode::Read, FsMode::Meta]
                },
            ]
        );
        assert_eq!(g.net.len(), 1);
        assert_eq!(
            g.anchored.net,
            [
                AnchoredNetGrant {
                    host: NetPart::Anchor(GrantAnchor::Env("HOST".into())),
                    port: NetPart::Anchor(GrantAnchor::Env("PORT".into())),
                    kinds: vec![NetKind::Listen],
                },
                AnchoredNetGrant {
                    host: NetPart::Literal("0.0.0.0".into()),
                    port: NetPart::Anchor(GrantAnchor::Env("PORT".into())),
                    kinds: vec![NetKind::Listen],
                },
            ]
        );
        assert!(g.entry_problems().is_empty(), "{:?}", g.entry_problems());
    }

    #[test]
    fn the_exe_anchor_parses_as_a_command_and_formats_back() {
        let source = ANCHORED.replace("exec: [env ORB_BUN_PATH,", "exec: [exe, env ORB_BUN_PATH,");
        let program = parse_str(&source).unwrap_or_else(|e| panic!("{e}"));
        assert!(program.app.os_grants.anchored.exec.contains(&AnchoredExec { anchor: GrantAnchor::Exe, path: None }));
        let text = format_program(&program);
        assert!(text.contains("exec: [") && text.contains("exe,"), "{text}");
        let again = parse_str(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert_eq!(again.app.os_grants, program.app.os_grants);
        assert!(parse_str(ANCHORED).unwrap().app.os_grants.anchored.exec.iter().all(|e| e.anchor != GrantAnchor::Exe), "control");
    }

    #[test]
    fn anchored_grants_format_back_to_source_that_parses_to_the_same_record() {
        let program = parse_str(ANCHORED).unwrap_or_else(|e| panic!("{e}"));
        let text = format_program(&program);
        assert!(
            text.contains("exe-dir: \"agent/**\": [read]")
                && text.contains("env ORB_BUN_PATH")
                && text.contains("env HOST, env PORT: [listen]"),
            "{text}"
        );
        let again = parse_str(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert_eq!(again.app.os_grants, program.app.os_grants);
    }

    #[test]
    fn a_lone_anchor_as_a_net_target_and_an_unknown_anchor_word_are_refused() {
        let lone = ANCHORED.replace("env HOST, env PORT: listen, ", "env HOST: [listen], ");
        assert!(
            parse_str(&lone).is_err(),
            "a net target needs both host and port"
        );
        let unknown = ANCHORED.replace("exe-dir: \"agent/**\"", "home-dir: \"agent/**\"");
        assert!(
            parse_str(&unknown).is_err(),
            "control: only the declared anchor words"
        );
    }

    #[test]
    fn a_credentials_grant_parses_formats_and_stays_closed_when_undeclared() {
        use orbital_core_base::os_grants::CredentialKind;
        let declared = "app a [\n  version: \"1.0.0\",\n  credentials: [admin]\n]\norbital O {\n  entity E {\n    id : string!\n  }\n}\n";
        let program = parse_str(declared).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(program.app.os_grants.credentials, [CredentialKind::Admin]);
        assert!(program.app.os_grants.credentials_allow(CredentialKind::Admin));
        let text = format_program(&program);
        assert!(text.contains("credentials: [admin]"), "{text}");
        let again = parse_str(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert_eq!(again.app.os_grants, program.app.os_grants);

        let control = parse_str(&declared.replace("credentials: [admin]", "stdio: [out]").replace(",\n  stdio", ",\n  stdio"))
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(control.app.os_grants.credentials.is_empty(), "control: no declaration grants nothing");
        assert!(!control.app.os_grants.credentials_allow(CredentialKind::Admin));
        let unknown = parse_str(&declared.replace("[admin]", "[superuser]"));
        assert!(unknown.is_err(), "an unknown credential kind is refused");
    }
}
