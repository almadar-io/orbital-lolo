//! Behavior-contract registry slice for the lolo resolver. Every package
//! publishes its contracts from its own `.lolo` files (`orb.source`), lowered on
//! demand and cached by content hash; there is no contracts sidecar.
//!
//! orbital-lolo runs BEFORE orbital-compiler and can't import the
//! compiler's data (circular dep). Each behavior's slim slice — per behavior
//! (`organism`), each trait's `entityContract.requires` + overridable
//! config-key types, and the page names — is derived from its `.lolo`.
//! `@almadar/std` is an installed behavior package like any other (no
//! embedded fallback, Phase 2) — `LoloContracts::load` errors when none is
//! found on the walk.
//!
//! Used by the resolver for parse-time `uses`-import checks: unknown
//! trait/page references, rebind row-constraints (target entity ⊇ requires),
//! and typed config overrides. The compiler re-verifies post-inline as a
//! backstop; this surfaces the error at the call site instead.

use orbital_core_base::behavior_packages::{BehaviorPackage, RegistrySource};
use orbital_core_base::read_set::ReadRecorder;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use thiserror::Error;

/// The prefix `@almadar/std`'s `orb` block declares — the std source on the
/// walk, ruling 3.
const STD_PREFIX: &str = "almadar-std";

/// One behavior (`std-modal`, `std-browse`, …) and its trait/page/orbital
/// contracts.
#[derive(Deserialize, Clone)]
pub struct Behavior {
    #[serde(default)]
    pub traits: HashMap<String, TraitContract>,
    #[serde(default)]
    pub pages: Vec<String>,
    /// Orbital contracts, keyed by orbital name — the `Alias.orbitals.X`
    /// surface (orbital-import Stage B). `#[serde(default)]` so a behavior
    /// baked before this field existed degrades to "no orbitals known"
    /// instead of failing to deserialize.
    #[serde(default)]
    pub orbitals: HashMap<String, OrbitalContract>,
    /// This behavior's app-level (organism-wide) declared config knobs →
    /// their lolo type, for typed `uses … { config { … } }` override checks.
    #[serde(default, rename = "appConfig")]
    pub app_config: HashMap<String, String>,
}

/// A single trait's parse-time-checkable contract.
#[derive(Deserialize, Clone)]
pub struct TraitContract {
    /// Entity fields the trait READS (`@entity.<field>`); a rebind target must
    /// supply all of these.
    #[serde(default)]
    pub requires: Vec<String>,
    /// Overridable config keys → their lolo type, for typed config-override
    /// checks.
    #[serde(default)]
    pub config: HashMap<String, String>,
    /// The declared shape of each knob that holds catalog keys (`MessageKey`, or one inside a list or record), so a
    /// caller's literal is qualified at the same positions.
    #[serde(default)]
    pub message_keys: HashMap<String, orbital_core_base::schema::ConfigField>,
    /// Knobs declared `!` with no default: every call site must supply them.
    #[serde(default, rename = "requiredConfig")]
    pub required_config: Vec<String>,
}

/// A single orbital's parse-time-checkable contract (orbital-import Stage B):
/// what `Alias.orbitals.X` publishes for a `config { … }` override to check
/// against.
#[derive(Deserialize, Clone)]
pub struct OrbitalContract {
    /// Overridable config keys → their lolo type, for typed config-override
    /// checks on an `orbital Local = Alias.orbitals.X { config { … } }`
    /// reference.
    #[serde(default)]
    pub config: HashMap<String, String>,
}

impl Behavior {
    pub fn has_trait(&self, name: &str) -> bool {
        self.traits.contains_key(name)
    }
    pub fn has_page(&self, name: &str) -> bool {
        self.pages.iter().any(|p| p == name)
    }
    pub fn has_orbital(&self, name: &str) -> bool {
        self.orbitals.contains_key(name)
    }
    pub fn trait_contract(&self, name: &str) -> Option<&TraitContract> {
        self.traits.get(name)
    }
    pub fn orbital_contract(&self, name: &str) -> Option<&OrbitalContract> {
        self.orbitals.get(name)
    }
}

/// A behavior name found in two installed (non-std) packages — never a
/// precedence rule, ruling 3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ambiguity {
    pub name: String,
    pub package_a: String,
    pub package_b: String,
}

#[derive(Debug, Error)]
pub enum LoadError {
    /// The package declares no `orb.source`: its contracts are derived from its
    /// `.lolo` files, so it has none to read.
    #[error(
        "ORB_BEHAVIOR_PACKAGE_NO_SOURCE: behavior package {package} declares no `orb.source` \
         (its `.lolo` tree), so its behavior contracts cannot be derived; reinstall a version \
         that ships `behaviors/lolo` and declares `orb.source`"
    )]
    NoLoloSource { package: String },
    /// No `almadar-std`-prefixed package was found among `packages` — the
    /// std contracts have no embedded fallback (Phase 2).
    #[error(
        "{}",
        orbital_core_base::behavior_packages::not_installed_message(
            orbital_core_base::behavior_packages::STD_PACKAGE
        )
    )]
    StdNotInstalled,
}

/// Where one package's contracts come from: its own `.lolo` files, lowered on
/// demand (`Live`), or an in-memory map (tests, [`LoloContracts::from_parts`]).
enum Slice {
    Declared(HashMap<String, Arc<Behavior>>),
    Live(LiveSlice),
}

/// A live package's `.lolo` tree, read through the one process-wide behavior index orbital-core keeps for it
/// (`indexed_registry`): walked on first use and again only once a folder it listed changed. A name two files claim is
/// refused there, never resolved to whichever was found last.
struct LiveSlice {
    root: PathBuf,
}

/// Why a live package's contract could not be looked up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContractError {
    /// The name is declared twice: in two packages, or by two files of one package.
    Ambiguous(Ambiguity),
    /// The package's `.lolo` tree could not be read.
    Unreadable { root: String, reason: String },
}

impl From<Ambiguity> for ContractError {
    fn from(ambiguity: Ambiguity) -> Self {
        ContractError::Ambiguous(ambiguity)
    }
}

impl LiveSlice {
    fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn index(&self, reads: &ReadRecorder) -> Result<Arc<HashMap<String, PathBuf>>, ContractError> {
        use orbital_core_base::behavior_packages::DiscoverError;
        orbital_core_base::behavior_packages::indexed_registry(&RegistrySource::Live(self.root.clone()), reads).map_err(|e| match e {
            DiscoverError::DuplicateBehaviorName { name, path_a, path_b } => ContractError::Ambiguous(Ambiguity {
                name,
                package_a: path_a.display().to_string(),
                package_b: path_b.display().to_string(),
            }),
            other => ContractError::Unreadable { root: self.root.display().to_string(), reason: other.to_string() },
        })
    }

    fn file(&self, key: &str, reads: &ReadRecorder) -> Result<Option<PathBuf>, ContractError> {
        Ok(self.index(reads)?.get(key).cloned())
    }

    fn keys(&self, reads: &ReadRecorder) -> Result<Vec<String>, ContractError> {
        Ok(self.index(reads)?.keys().cloned().collect())
    }
}

/// The loaded contracts ladder for one lower: std first (authoritative — a
/// miss there never falls through to the other packages' std-named entries,
/// since there are none by construction), then every other installed
/// package in walk order. See [`LoloContracts::get_behavior`].
pub struct LoloContracts {
    std: Slice,
    /// (`name@version` label, the package's `orb.prefix`, its contracts).
    others: Vec<(String, String, Slice)>,
    /// The packages a live behavior is lowered against.
    packages: Vec<BehaviorPackage>,
}

/// One live behavior file, lowered: its program and the contract it publishes.
enum LiveLowering {
    /// The program (none when only the contract was asked for and the program was pushed out) and the contract.
    Lowered(Option<Arc<orbital_core_base::schema::OrbitalSchema>>, Arc<Behavior>),
    /// An import cycle reached this file while it was being lowered: neither is known yet.
    Cycle,
    /// This content did not lower before and nothing it read has changed: the same error, not lowered again.
    Failed(crate::LoloError),
}

/// How many lowered programs the live lowering keeps; a file's contract is kept whatever this is.
const LOWERED_PROGRAMS_KEPT: usize = 64;

type LiveKey = (PathBuf, Vec<(String, String, PathBuf, Option<PathBuf>)>);

/// One file's lowering: its content hash, its program while it is among the most recently used, its contract and the reads it took.
struct LiveFailure {
    hash: [u8; 32],
    error: crate::LoloError,
    reads: orbital_core_base::read_set::ReadSet,
}

struct LiveEntry {
    hash: [u8; 32],
    stamp: Option<String>,
    schema: Option<Arc<orbital_core_base::schema::OrbitalSchema>>,
    behavior: Arc<Behavior>,
    reads: orbital_core_base::read_set::ReadSet,
}

/// Every lowered file's contract, and the programs of the [`LOWERED_PROGRAMS_KEPT`] most recently used ones (`recent`,
/// oldest first): a process that reads the whole catalog keeps every contract, never every program.
#[derive(Default)]
struct LiveCache {
    entries: HashMap<LiveKey, LiveEntry>,
    failures: HashMap<LiveKey, LiveFailure>,
    recent: std::collections::VecDeque<LiveKey>,
    /// Files being lowered right now and the thread lowering each: another asker waits for it (`lowered_signal`).
    in_flight: HashMap<LiveKey, std::thread::ThreadId>,
    /// The file each parked thread waits for, so a wait that would close a cycle across threads is refused.
    waiting: HashMap<std::thread::ThreadId, LiveKey>,
}

fn lowered_signal() -> &'static std::sync::Condvar {
    static SIGNAL: OnceLock<std::sync::Condvar> = OnceLock::new();
    SIGNAL.get_or_init(std::sync::Condvar::new)
}

/// Marks a file as being lowered by this thread; dropping it (also on unwind) wakes everyone waiting for it.
struct InFlight(LiveKey);

impl Drop for InFlight {
    fn drop(&mut self) {
        live_cache().lock().unwrap_or_else(|e| e.into_inner()).in_flight.remove(&self.0);
        lowered_signal().notify_all();
    }
}

impl LiveCache {
    /// True when waiting for `key` would wait, through other parked threads, on a file this thread is lowering.
    fn wait_closes_a_cycle(&self, key: &LiveKey, me: std::thread::ThreadId) -> bool {
        let mut at = key;
        for _ in 0..=self.waiting.len() {
            let Some(owner) = self.in_flight.get(at) else { return false };
            if *owner == me {
                return true;
            }
            match self.waiting.get(owner) {
                Some(next) => at = next,
                None => return false,
            }
        }
        true
    }

    fn touch(&mut self, key: &LiveKey) {
        self.recent.retain(|k| k != key);
        self.recent.push_back(key.clone());
        while self.recent.len() > LOWERED_PROGRAMS_KEPT {
            if let Some(oldest) = self.recent.pop_front() {
                if let Some(entry) = self.entries.get_mut(&oldest) {
                    entry.schema = None;
                }
            }
        }
    }
}

fn live_cache() -> &'static Mutex<LiveCache> {
    static CACHE: OnceLock<Mutex<LiveCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(LiveCache::default()))
}

#[cfg(test)]
thread_local! {
    static LOWERINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn attempts() -> &'static Mutex<HashMap<PathBuf, usize>> {
    static ATTEMPTS: OnceLock<Mutex<HashMap<PathBuf, usize>>> = OnceLock::new();
    ATTEMPTS.get_or_init(Default::default)
}

#[cfg(test)]
fn lowering_attempts(path: &Path) -> usize {
    attempts().lock().expect("attempts poisoned").get(path).copied().unwrap_or(0)
}

#[cfg(test)]
fn kept_programs() -> usize {
    live_cache().lock().expect("live lowering cache poisoned").entries.values().filter(|e| e.schema.is_some()).count()
}

/// A live behavior file lowered against `packages` once per content: the contract check and the loader that inlines
/// the behavior read the same lowering, keyed by path, content hash and package set, so a file is lowered once
/// whichever asks first and again only when it, or a file its lowering read, changes, or when its program was pushed
/// out of the [`LOWERED_PROGRAMS_KEPT`] most recent and `want_program` asks for it again.
fn live_lowering(path: &Path, packages: &[BehaviorPackage], want_program: bool, recorder: &ReadRecorder) -> Result<LiveLowering, crate::LoloError> {
    thread_local! {
        static LOWERING: std::cell::RefCell<std::collections::HashSet<PathBuf>> = Default::default();
    }
    let label = path.display().to_string();
    let key: LiveKey = (
        path.to_path_buf(),
        packages.iter().map(|p| (p.name.clone(), p.version.clone(), p.root.clone(), p.lolo_source.clone())).collect(),
    );
    if orbital_core_base::read_set::is_immutable(path) {
        let mut cache = live_cache().lock().expect("live lowering cache poisoned");
        let hit = cache.entries.get(&key).filter(|e| recorder.is_current(&e.reads)).map(|e| (e.schema.clone(), Arc::clone(&e.behavior), e.reads.clone()));
        if let Some((schema, behavior, reads)) = hit {
            if !want_program || schema.is_some() {
                recorder.note(path);
                recorder.replay(&reads);
                if schema.is_some() {
                    cache.touch(&key);
                }
                return Ok(LiveLowering::Lowered(schema, behavior));
            }
        }
    }
    let stamp = orbital_core_base::read_set::stamp(path);
    if stamp.is_some() {
        let mut cache = live_cache().lock().expect("live lowering cache poisoned");
        let hit = cache.entries.get(&key).filter(|e| e.stamp == stamp && recorder.is_current(&e.reads)).map(|e| (e.schema.clone(), Arc::clone(&e.behavior), e.reads.clone()));
        if let Some((schema, behavior, reads)) = hit {
            if !want_program || schema.is_some() {
                recorder.note(path);
                recorder.replay(&reads);
                if schema.is_some() {
                    cache.touch(&key);
                }
                return Ok(LiveLowering::Lowered(schema, behavior));
            }
        }
    }
    let source = recorder.read_to_string(path)
        .map_err(|e| crate::LoloError::Io { path: label.clone(), message: e.to_string() })?;
    let hash: [u8; 32] = Sha256::digest(source.as_bytes()).into();
    let _in_flight = {
        let mut cache = live_cache().lock().expect("live lowering cache poisoned");
        let hit = cache.entries.get(&key).filter(|e| e.hash == hash && recorder.is_current(&e.reads)).map(|e| (e.schema.clone(), Arc::clone(&e.behavior), e.reads.clone()));
        if let Some((schema, behavior, reads)) = hit {
            if !want_program || schema.is_some() {
                recorder.replay(&reads);
                if schema.is_some() {
                    cache.touch(&key);
                }
                return Ok(LiveLowering::Lowered(schema, behavior));
            }
        }
        let failed = cache.failures.get(&key).filter(|f| f.hash == hash && recorder.is_current(&f.reads)).map(|f| (f.error.clone(), f.reads.clone()));
        if let Some((error, reads)) = failed {
            recorder.replay(&reads);
            return Ok(LiveLowering::Failed(error));
        }
        let me = std::thread::current().id();
        match cache.in_flight.get(&key).copied() {
            Some(owner) if owner != me && !cache.wait_closes_a_cycle(&key, me) => {
                cache.waiting.insert(me, key.clone());
                let mut cache = lowered_signal()
                    .wait_while(cache, |c| c.in_flight.get(&key).is_some_and(|owner| *owner != me))
                    .unwrap_or_else(|e| e.into_inner());
                cache.waiting.remove(&me);
                drop(cache);
                return live_lowering(path, packages, want_program, recorder);
            }
            Some(_) => None,
            None => {
                cache.in_flight.insert(key.clone(), me);
                Some(InFlight(key.clone()))
            }
        }
    };
    if !LOWERING.with(|l| l.borrow_mut().insert(path.to_path_buf())) {
        return Ok(LiveLowering::Cycle);
    }
    #[cfg(test)]
    LOWERINGS.with(|n| n.set(n.get() + 1));
    #[cfg(test)]
    {
        *attempts().lock().expect("attempts poisoned").entry(path.to_path_buf()).or_insert(0) += 1;
    }
    recorder.begin();
    let lowered = crate::traced_parse(&source, &label).and_then(|ast| {
        tracing::debug_span!(target: orbital_core_base::logging::ns::LOLO, "lower", file = %label)
            .in_scope(|| {
                crate::lower::lower_to_orb_with_prior_with(
                    &ast,
                    None,
                    &crate::LowerOptions { packages: packages.to_vec(), reads: recorder.clone(), ..Default::default() },
                )
            })
            .map_err(|inner| crate::LoloError::Lower { path: label.clone(), inner: Box::new(inner) })
    });
    let reads = recorder.end();
    LOWERING.with(|l| l.borrow_mut().remove(path));
    let lowered = match lowered {
        Ok(lowered) => lowered,
        Err(error) => {
            let mut cache = live_cache().lock().expect("live lowering cache poisoned");
            cache.failures.insert(key, LiveFailure { hash, error: error.clone(), reads });
            return Err(error);
        }
    };
    let schema = Arc::new(lowered);
    let behavior = Arc::new(Behavior::from_program(&schema));
    let mut cache = live_cache().lock().expect("live lowering cache poisoned");
    cache.failures.remove(&key);
    cache.entries.insert(key.clone(), LiveEntry { hash, stamp, schema: Some(Arc::clone(&schema)), behavior: Arc::clone(&behavior), reads });
    cache.touch(&key);
    Ok(LiveLowering::Lowered(Some(schema), behavior))
}

/// The contract a live behavior file publishes; `None` while an import cycle is lowering it, or when it does not
/// lower (the compiler re-verifies the call site).
fn live_contract(path: &Path, packages: &[BehaviorPackage], reads: &ReadRecorder) -> Option<Arc<Behavior>> {
    match live_lowering(path, packages, false, reads) {
        Ok(LiveLowering::Lowered(_, behavior)) => Some(behavior),
        Ok(LiveLowering::Cycle) | Ok(LiveLowering::Failed(_)) => None,
        Err(e) => {
            tracing::warn!(target: orbital_core_base::logging::ns::LOLO, path = %path.display(), error = %e, "live behavior did not lower; its contract is unknown");
            None
        }
    }
}

/// The program the `.lolo` file at `path` lowers to against `packages`: the one lowering the contract check shares
/// ([`live_lowering`]), or, while an import cycle is lowering the file, a lowering of its own.
pub fn lower_live_file(path: &Path, packages: &[BehaviorPackage], reads: &ReadRecorder) -> Result<orbital_core_base::schema::OrbitalSchema, crate::LoloError> {
    match live_lowering(path, packages, true, reads)? {
        LiveLowering::Lowered(Some(schema), _) => Ok((*schema).clone()),
        LiveLowering::Failed(error) => Err(error),
        LiveLowering::Lowered(None, _) | LiveLowering::Cycle => {
            let label = path.display().to_string();
            let source = reads.read_to_string(path)
                .map_err(|e| crate::LoloError::Io { path: label.clone(), message: e.to_string() })?;
            let ast = crate::traced_parse(&source, &label)?;
            crate::lower::lower_to_orb_with_prior_with(&ast, None, &crate::LowerOptions { packages: packages.to_vec(), reads: reads.clone(), ..Default::default() })
                .map_err(|inner| crate::LoloError::Lower { path: label, inner: Box::new(inner) })
        }
    }
}

/// The trait names a live `.lolo` file declares (none while it does not parse), parsed once per file state: a path under
/// an immutable root is never read again, any other is read again when its stamp changed (G-ORB-666).
fn declared_traits(path: &Path, reads: &ReadRecorder) -> Result<Arc<Vec<String>>, ContractError> {
    type Declared = HashMap<PathBuf, (Option<String>, Arc<Vec<String>>)>;
    static CACHE: OnceLock<Mutex<Declared>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let stamp = if orbital_core_base::read_set::is_immutable(path) { None } else { orbital_core_base::read_set::stamp(path) };
    let hit = cache.lock().expect("declared traits cache poisoned").get(path).filter(|(seen, _)| *seen == stamp).map(|(_, names)| Arc::clone(names));
    if let Some(names) = hit {
        reads.note(path);
        return Ok(names);
    }
    let source = reads.read_to_string(path)
        .map_err(|e| ContractError::Unreadable { root: path.display().to_string(), reason: e.to_string() })?;
    let names: Arc<Vec<String>> = Arc::new(
        crate::parser::parse_str(&source)
            .map(|program| program.orbitals.iter().flat_map(|o| o.traits.iter().map(|t| t.name.clone())).collect())
            .unwrap_or_default(),
    );
    cache.lock().expect("declared traits cache poisoned").insert(path.to_path_buf(), (stamp, Arc::clone(&names)));
    Ok(names)
}

impl Slice {
    fn load(pkg: &BehaviorPackage) -> Result<Slice, LoadError> {
        let root = match (&pkg.registry, &pkg.lolo_source) {
            (RegistrySource::Live(root), _) => root.clone(),
            (_, Some(source)) => source.clone(),
            (_, None) => {
                return Err(LoadError::NoLoloSource {
                    package: format!("{}@{}", pkg.name, pkg.version),
                })
            }
        };
        Ok(Slice::Live(LiveSlice::new(root)))
    }

    fn get(&self, key: &str, packages: &[BehaviorPackage], reads: &ReadRecorder) -> Result<Option<Arc<Behavior>>, ContractError> {
        match self {
            Slice::Declared(map) => Ok(map.get(key).cloned()),
            Slice::Live(live) => Ok(live.file(key, reads)?.and_then(|file| live_contract(&file, packages, reads))),
        }
    }

    fn keys(&self, reads: &ReadRecorder) -> Result<Vec<String>, ContractError> {
        match self {
            Slice::Declared(map) => Ok(map.keys().cloned().collect()),
            Slice::Live(live) => live.keys(reads),
        }
    }

    fn declares_trait(&self, key: &str, member: &str, reads: &ReadRecorder) -> Result<bool, ContractError> {
        match self {
            Slice::Declared(map) => Ok(map.get(key).is_some_and(|b| b.has_trait(member))),
            Slice::Live(live) => {
                let Some(file) = live.file(key, reads)? else { return Ok(false) };
                Ok(declared_traits(&file, reads)?.iter().any(|t| t == member))
            }
        }
    }
}

impl LoloContracts {
    /// Load every package's contracts once: its `.lolo` tree, read per behavior
    /// on demand. A package whose `orb.prefix` is `almadar-std` supplies the
    /// std slice; every other package is searched in walk order on a std miss.
    /// No `almadar-std` package among `packages` → [`LoadError::StdNotInstalled`].
    /// Parsed once per process for one set of contracts files: the cache key is
    /// each file's path, size and modified time, so an edited file is read again.
    pub fn load_shared(packages: &[BehaviorPackage]) -> Result<Arc<LoloContracts>, LoadError> {
        type Key = Vec<(PathBuf, String, String, String, PathBuf, Option<PathBuf>)>;
        static CACHE: OnceLock<Mutex<HashMap<Key, Arc<LoloContracts>>>> = OnceLock::new();
        let key: Key = packages
            .iter()
            .map(|pkg| {
                (
                    pkg.root.clone(),
                    pkg.prefix.clone(),
                    pkg.name.clone(),
                    pkg.version.clone(),
                    pkg.registry.root().to_path_buf(),
                    pkg.lolo_source.clone(),
                )
            })
            .collect();
        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Some(hit) = cache.lock().expect("contracts cache poisoned").get(&key) {
            return Ok(Arc::clone(hit));
        }
        let loaded = Arc::new(LoloContracts::load(packages)?);
        let mut map = cache.lock().expect("contracts cache poisoned");
        map.retain(|k, _| k.iter().map(|e| &e.0).ne(key.iter().map(|e| &e.0)));
        map.insert(key, Arc::clone(&loaded));
        Ok(loaded)
    }

    pub fn load(packages: &[BehaviorPackage]) -> Result<LoloContracts, LoadError> {
        let mut std_source: Option<Slice> = None;
        let mut others = Vec::new();
        for pkg in packages {
            let slice = Slice::load(pkg)?;
            if pkg.prefix == STD_PREFIX {
                std_source = Some(slice);
            } else {
                others.push((
                    format!("{}@{}", pkg.name, pkg.version),
                    pkg.prefix.clone(),
                    slice,
                ));
            }
        }
        Ok(LoloContracts {
            std: std_source.ok_or(LoadError::StdNotInstalled)?,
            others,
            packages: packages.to_vec(),
        })
    }

    /// Look up a behavior's contract by its key (e.g. `std-modal`), applying
    /// ruling 3: std first (authoritative — a miss there does NOT fall
    /// through to the other packages' std-named entries, since there are
    /// none by construction); on a std miss, search every other package: one
    /// hit resolves it, two is an [`Ambiguity`], none is `Ok(None)`.
    pub fn get_behavior(&self, key: &str, reads: &ReadRecorder) -> Result<Option<Arc<Behavior>>, ContractError> {
        if let Some(behavior) = self.std.get(key, &self.packages, reads)? {
            return Ok(Some(behavior));
        }

        let mut found: Option<(&str, Arc<Behavior>)> = None;
        for (name_version, _, slice) in &self.others {
            if let Some(behavior) = slice.get(key, &self.packages, reads)? {
                match found {
                    None => found = Some((name_version.as_str(), behavior)),
                    Some((first, _)) => {
                        return Err(Ambiguity {
                            name: key.to_string(),
                            package_a: first.to_string(),
                            package_b: name_version.clone(),
                        }
                        .into());
                    }
                }
            }
        }
        Ok(found.map(|(_, behavior)| behavior))
    }

    /// The import paths of every installed behavior that declares a trait named `member`, in path order.
    /// A behavior whose source does not parse declares nothing here; lowering it reports its own error.
    pub fn trait_declarers(&self, member: &str, reads: &ReadRecorder) -> Result<Vec<String>, ContractError> {
        let mut out = Vec::new();
        let slices = std::iter::once((STD_PREFIX, &self.std)).chain(self.others.iter().map(|(_, prefix, slice)| (prefix.as_str(), slice)));
        for (prefix, slice) in slices {
            for key in slice.keys(reads)? {
                if slice.declares_trait(&key, member, reads)? {
                    out.push(import_path(prefix, &key));
                }
            }
        }
        out.sort();
        Ok(out)
    }

    /// Contracts assembled in memory (tests; callers that already hold the maps).
    pub fn from_parts(
        std: HashMap<String, Behavior>,
        others: Vec<(String, String, HashMap<String, Behavior>)>,
    ) -> LoloContracts {
        let declared = |m: HashMap<String, Behavior>| {
            Slice::Declared(m.into_iter().map(|(k, v)| (k, Arc::new(v))).collect())
        };
        LoloContracts {
            std: declared(std),
            others: others
                .into_iter()
                .map(|(n, p, m)| (n, p, declared(m)))
                .collect(),
            packages: Vec::new(),
        }
    }

    /// Every installed behavior as `(import path, key)`: std's as
    /// `std/behaviors/<key>`, another package's as `<orb.prefix>/<key>` —
    /// the spellings `uses … from "…"` resolves (see [`behavior_key_from_path`]).
    pub fn import_paths(&self, reads: &ReadRecorder) -> Result<Vec<(String, String)>, ContractError> {
        let mut out: Vec<(String, String)> = self
            .std
            .keys(reads)?
            .into_iter()
            .map(|k| (import_path(STD_PREFIX, &k), k))
            .collect();
        for (_, prefix, slice) in &self.others {
            out.extend(
                slice
                    .keys(reads)?
                    .into_iter()
                    .map(|k| (import_path(prefix, &k), k)),
            );
        }
        out.sort();
        Ok(out)
    }
}

/// `@almadar/core`'s `jsToLolo`: a JS runtime type name as its lolo type.
fn js_to_lolo(t: &str) -> String {
    match t {
        "string" | "number" | "boolean" | "array" | "object" => t.to_string(),
        "integer" => "number".to_string(),
        "" => "string".to_string(),
        other => other.to_string(),
    }
}

/// `@almadar/core`'s `inferConfigType`: the knob's declared type, else its
/// default's runtime type; then [`js_to_lolo`].
fn config_types(
    config: Option<&orbital_core_base::collections::IndexMap<String, orbital_core_base::schema::ConfigField>>,
) -> HashMap<String, String> {
    use orbital_core_base::schema::SExpression;
    config
        .into_iter()
        .flatten()
        .map(|(key, field)| {
            let inferred = if !field.field_type.is_empty() {
                field.field_type.clone()
            } else {
                match &field.default {
                    Some(SExpression::Array(_)) => "array".to_string(),
                    Some(SExpression::String(_)) => "string".to_string(),
                    Some(SExpression::Number(_)) => "number".to_string(),
                    Some(SExpression::Bool(_)) => "boolean".to_string(),
                    Some(SExpression::Object(_)) => "object".to_string(),
                    _ => String::new(),
                }
            };
            (key.clone(), js_to_lolo(&inferred))
        })
        .collect()
}

/// A composed trait's config: a knob it only wires (`knob: @config.X`, tagged
/// `unknown` — it declares no type) takes the type of the orbital's or app's
/// own declared knob `X`; an unresolved wiring stays `unknown` (unchecked).
fn wired_config_types(
    config: Option<&orbital_core_base::collections::IndexMap<String, orbital_core_base::schema::ConfigField>>,
    orbital: Option<&orbital_core_base::collections::IndexMap<String, orbital_core_base::schema::ConfigField>>,
    app: Option<&orbital_core_base::collections::IndexMap<String, orbital_core_base::schema::ConfigField>>,
) -> HashMap<String, String> {
    use orbital_core_base::schema::SExpression;
    let mut types = config_types(config);
    let own = config_types(orbital);
    let shared = config_types(app);
    for (key, field) in config.into_iter().flatten() {
        if field.field_type != "unknown" {
            continue;
        }
        let Some(SExpression::String(binding)) = &field.default else {
            continue;
        };
        let Some(source) = binding.strip_prefix("@config.") else {
            continue;
        };
        if let Some(t) = own.get(source).or_else(|| shared.get(source)) {
            types.insert(key.clone(), t.clone());
        }
    }
    types
}

fn required_knobs(
    config: Option<&orbital_core_base::collections::IndexMap<String, orbital_core_base::schema::ConfigField>>,
) -> Vec<String> {
    let mut keys: Vec<String> = config
        .into_iter()
        .flatten()
        .filter(|(_, f)| f.required == Some(true) && f.default.is_none())
        .map(|(k, _)| k.clone())
        .collect();
    keys.sort();
    keys
}

impl Behavior {
    /// The contract a lowered program publishes — `@almadar/core`'s
    /// `buildLoloBehaviorContracts` rule for a behavior read from its own
    /// program: each trait's `entityContract.requires` and config types (a
    /// composed trait by its local name), the page names, each orbital's
    /// config and the app config.
    pub fn from_program(schema: &orbital_core_base::schema::types::OrbitalSchema) -> Behavior {
        use orbital_core_base::schema::{PageRef, TraitReference};
        let mut traits = HashMap::new();
        let mut pages = Vec::new();
        let mut orbitals = HashMap::new();
        for orbital in &schema.orbitals {
            for t in &orbital.traits {
                let (name, contract) = match t {
                    TraitReference::Inline(_) | TraitReference::Bound { .. } => {
                        let Some(def) = orbital_core_eval::link::linked(t) else {
                            continue;
                        };
                        (
                        def.name.clone(),
                        TraitContract {
                            requires: def
                                .entity_contract
                                .as_ref()
                                .map(|c| c.requires.clone())
                                .unwrap_or_default(),
                            config: config_types(def.config.as_ref()),
                            required_config: required_knobs(def.config.as_ref()),
                            message_keys: def
                                .config
                                .iter()
                                .flatten()
                                .filter(|(_, f)| !orbital_core_base::messages::message_key_paths(f).is_empty())
                                .map(|(k, f)| (k.clone(), f.clone()))
                                .collect(),
                        },
                        )
                    }
                    TraitReference::Reference {
                        reference,
                        binding,
                        ..
                    } => {
                        let config = &binding.config;
                        let Some(name) = binding.name.clone().or_else(|| {
                            reference
                                .as_deref()
                                .and_then(|r| r.rsplit('.').next())
                                .map(str::to_string)
                        }) else {
                            continue;
                        };
                        (
                            name,
                            TraitContract {
                                requires: Vec::new(),
                                required_config: Vec::new(),
                                message_keys: config
                                    .iter()
                                    .flatten()
                                    .filter(|(_, f)| !orbital_core_base::messages::message_key_paths(f).is_empty())
                                    .map(|(k, f)| (k.clone(), f.clone()))
                                    .collect(),
                                config: wired_config_types(
                                    config.as_ref(),
                                    orbital.config.as_ref(),
                                    schema.config.as_ref(),
                                ),
                            },
                        )
                    }
                };
                traits.entry(name).or_insert(contract);
            }
            for p in orbital.pages.iter().flatten() {
                let name = match p {
                    PageRef::Inline(def) => Some(def.name.clone()),
                    other => other
                        .reference_string()
                        .and_then(|r| r.rsplit('.').next())
                        .map(str::to_string),
                };
                if let Some(name) = name.filter(|n| !n.is_empty() && !pages.contains(n)) {
                    pages.push(name);
                }
            }
            orbitals.insert(
                orbital.name.clone(),
                OrbitalContract {
                    config: config_types(orbital.config.as_ref()),
                },
            );
        }
        pages.sort();
        Behavior {
            traits,
            pages,
            orbitals,
            app_config: config_types(schema.config.as_ref()),
        }
    }
}

/// The path a `uses … from "…"` line imports behavior `key` of the package
/// with `orb.prefix` `prefix` by: std's as `std/behaviors/<key>`, another
/// package's as `<prefix>/<key>`.
pub fn import_path(prefix: &str, key: &str) -> String {
    if prefix == STD_PREFIX {
        format!("std/behaviors/{key}")
    } else {
        format!("{prefix}/{key}")
    }
}

/// Behavior key from a `uses … from "<path>"` path: the last path segment
/// minus an `.orb`/`.lolo` extension (`std/behaviors/std-modal` → `std-modal`,
/// browse form `@std/ui/core/atoms/std-stats.lolo` → `std-stats`). Local-file
/// imports (`./x.orb`) have no registry entry; callers treat a `None` lookup
/// as "unknown, skip".
pub fn behavior_key_from_path(path: &str) -> &str {
    let trimmed = path.trim_end_matches(".orb");
    let trimmed = trimmed.trim_end_matches(".lolo");
    trimmed.rsplit('/').next().unwrap_or(trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn std_imports_as_std_behaviors_and_another_package_by_its_prefix() {
        assert_eq!(
            import_path("almadar-std", "std-stat-band"),
            "std/behaviors/std-stat-band"
        );
        assert_eq!(
            import_path("almadar-behaviors", "std-orb-docex-tasks"),
            "almadar-behaviors/std-orb-docex-tasks"
        );
    }


    fn live_tree(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("orb-live-slice-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("atoms")).expect("tree");
        std::fs::write(root.join("atoms").join("std-a.lolo"), "").expect("file");
        root
    }

    #[test]
    fn a_name_two_files_of_one_package_claim_is_refused_naming_both() {
        let root = live_tree("duplicate");
        std::fs::create_dir_all(root.join("organisms")).expect("dir");
        std::fs::write(root.join("organisms").join("std-a.lolo"), "").expect("file");
        let Err(ContractError::Ambiguous(amb)) = LiveSlice::new(root.clone()).file("std-a", &ReadRecorder::new()) else { panic!("the duplicate is refused") };
        assert_eq!(amb.name, "std-a");
        assert!(amb.package_a.ends_with("std-a.lolo") && amb.package_b.ends_with("std-a.lolo") && amb.package_a != amb.package_b);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn control_distinct_names_in_one_package_are_both_found() {
        let root = live_tree("distinct");
        std::fs::create_dir_all(root.join("organisms")).expect("dir");
        std::fs::write(root.join("organisms").join("std-b.lolo"), "").expect("file");
        let slice = LiveSlice::new(root.clone());
        assert!(slice.file("std-a", &ReadRecorder::new()).unwrap().is_some() && slice.file("std-b", &ReadRecorder::new()).unwrap().is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn edge_an_unreadable_package_tree_is_an_error_not_an_empty_package() {
        let root = std::env::temp_dir().join(format!("orb-live-slice-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert!(matches!(LiveSlice::new(root).file("std-a", &ReadRecorder::new()), Err(ContractError::Unreadable { .. })));
    }

    fn age(dir: &std::path::Path) {
        let past = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        std::fs::File::open(dir).and_then(|f| f.set_modified(past)).expect("set dir time");
    }

    #[test]
    fn a_file_added_to_a_folder_whose_time_is_set_back_is_still_found() {
        let root = live_tree("unchanged");
        age(&root);
        age(&root.join("atoms"));
        let slice = LiveSlice::new(root.clone());
        assert!(slice.file("std-a", &ReadRecorder::new()).unwrap().is_some(), "an indexed key is found");
        assert!(slice.file("std-b", &ReadRecorder::new()).unwrap().is_none(), "a key no file names is a miss");
        std::fs::write(root.join("atoms").join("std-b.lolo"), "").expect("file");
        age(&root.join("atoms"));
        assert!(slice.file("std-b", &ReadRecorder::new()).unwrap().is_some(), "the folder's size moved, so the index reads it again");
        std::fs::write(root.join("atoms").join("std-c.lolo"), "").expect("file");
        assert!(slice.file("std-c", &ReadRecorder::new()).unwrap().is_some(), "control: a file added since the scan is found");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_directory_stamped_close_to_the_scan_is_read_again_on_a_miss() {
        let root = live_tree("racy");
        let slice = LiveSlice::new(root.clone());
        assert!(slice.file("std-a", &ReadRecorder::new()).unwrap().is_some());
        std::fs::write(root.join("atoms").join("std-d.lolo"), "").expect("file");
        assert!(slice.file("std-d", &ReadRecorder::new()).unwrap().is_some(), "a recently stamped directory cannot prove itself unchanged");
        let _ = std::fs::remove_dir_all(&root);
    }


    /// A minimal installed `@almadar/std` with no behaviors: every lowering needs some std.
    fn minimal_std(dir: &std::path::Path) -> Vec<BehaviorPackage> {
        let root = dir.join("almadar-std");
        let registry = root.join("behaviors/registry");
        let source = root.join("behaviors/lolo");
        std::fs::create_dir_all(&registry).expect("registry");
        std::fs::create_dir_all(&source).expect("source");
        std::fs::write(root.join("package.json"), r#"{"name":"@almadar/std","version":"0.0.1","orb":{"prefix":"almadar-std","registry":"behaviors/registry","language":">=0.0.0"}}"#).expect("package.json");
        vec![BehaviorPackage {
            name: "@almadar/std".to_string(),
            version: "0.0.1".to_string(),
            prefix: "almadar-std".to_string(),
            root,
            registry: RegistrySource::Materialized(registry),
            files: Vec::new(),
            lolo_source: Some(source),
            vectors: None,
            sidecars: Vec::new(),
            language_range: ">=0.0.0".to_string(),
            std_peer_range: None,
            core_range: None,
            is_link: false,
        }]
    }

    fn tiny(dir: &std::path::Path, name: &str) -> PathBuf {
        let path = dir.join(format!("{name}.lolo"));
        std::fs::write(&path, format!("app {name} [\n  version: \"1.0.0\",\n]\n\norbital O{} {{\n  entity E [runtime] {{\n    id : string!\n  }}\n\n  trait T -> E {{\n    initial: idle\n\n    state idle {{\n      INIT -> idle\n    }}\n  }}\n}}\n", name.replace('-', "_"))).expect("write");
        path
    }

    #[test]
    fn lowered_programs_kept_never_pass_the_bound() {
        let dir = std::env::temp_dir().join(format!("orb-live-bound-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let std = minimal_std(&dir);
        for i in 0..LOWERED_PROGRAMS_KEPT + 5 {
            lower_live_file(&tiny(&dir, &format!("bound-{i}")), &std, &ReadRecorder::new()).expect("lowers");
        }
        assert!(kept_programs() <= LOWERED_PROGRAMS_KEPT, "{} programs kept", kept_programs());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_under_an_immutable_root_is_lowered_once_into_the_snapshot_and_never_read_again() {
        let root = std::env::temp_dir().join(format!("orb-live-immutable-{}", std::process::id()));
        let frozen = root.join("snapshot");
        let live = std::env::temp_dir().join(format!("orb-live-mutable-{}", std::process::id()));
        for dir in [&frozen, &live] {
            let _ = std::fs::remove_dir_all(dir);
            std::fs::create_dir_all(dir).expect("dir");
        }
        let _ = orbital_core_base::read_set::declare_immutable_roots(vec![root.clone()]);
        let std = minimal_std(&frozen);
        let (inside, outside) = (tiny(&frozen, "snap"), tiny(&live, "ctrl"));
        let first = serde_json::to_value(lower_live_file(&inside, &std, &ReadRecorder::new()).expect("lowers")).expect("json");
        let control = serde_json::to_value(lower_live_file(&outside, &std, &ReadRecorder::new()).expect("lowers")).expect("json");
        std::fs::write(&inside, std::fs::read_to_string(&inside).unwrap().replace("Osnap", "Ochanged")).expect("write");
        std::fs::write(&outside, std::fs::read_to_string(&outside).unwrap().replace("Octrl", "Ochanged")).expect("write");
        let again = serde_json::to_value(lower_live_file(&inside, &std, &ReadRecorder::new()).expect("lowers")).expect("json");
        let control_again = serde_json::to_value(lower_live_file(&outside, &std, &ReadRecorder::new()).expect("lowers")).expect("json");
        assert_eq!(first, again, "a file under an immutable root is served from the snapshot, not read again");
        assert_ne!(control, control_again, "control: a file outside it is read again and its change is seen");
        for dir in [&frozen, &live] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn a_rewrite_of_identical_content_is_not_lowered_again_and_an_edit_is() {
        let dir = std::env::temp_dir().join(format!("orb-live-rewrite-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let std = minimal_std(&dir);
        let path = tiny(&dir, "rew");
        let lowerings = || LOWERINGS.with(std::cell::Cell::get);
        let before = lowerings();
        lower_live_file(&path, &std, &ReadRecorder::new()).expect("lowers");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, &text).expect("write");
        lower_live_file(&path, &std, &ReadRecorder::new()).expect("lowers");
        assert_eq!(lowerings(), before + 1, "same content, new stamp: reused by content hash");
        std::fs::write(&path, text.replace("Orew", "Oedited")).expect("write");
        lower_live_file(&path, &std, &ReadRecorder::new()).expect("lowers");
        assert_eq!(lowerings(), before + 2, "an edited source is lowered again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_open_of_an_unchanged_file_lowers_nothing_and_an_edit_lowers_again() {
        let dir = std::env::temp_dir().join(format!("orb-live-open-twice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let std = minimal_std(&dir);
        let path = tiny(&dir, "twice");
        let lowerings = || LOWERINGS.with(std::cell::Cell::get);
        let before = lowerings();
        let first = serde_json::to_value(lower_live_file(&path, &std, &ReadRecorder::new()).expect("lowers")).expect("json");
        assert_eq!(lowerings(), before + 1, "the first open lowers the file");
        let second = serde_json::to_value(lower_live_file(&path, &std, &ReadRecorder::new()).expect("lowers")).expect("json");
        assert!(live_contract(&path, &std, &ReadRecorder::new()).is_some());
        assert_eq!(lowerings(), before + 1, "a second open of the same content lowers nothing, program or contract");
        assert_eq!(first, second);
        std::fs::write(&path, std::fs::read_to_string(&path).unwrap().replace("Otwice", "Oedited")).expect("write");
        lower_live_file(&path, &std, &ReadRecorder::new()).expect("lowers");
        assert_eq!(lowerings(), before + 2, "control: an edit lowers again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_trait_list_is_read_once_per_file_state_and_never_again_under_an_immutable_root() {
        let root = std::env::temp_dir().join(format!("orb-live-immutable-{}", std::process::id()));
        let frozen = root.join("traits");
        let live = std::env::temp_dir().join(format!("orb-live-traits-{}", std::process::id()));
        for dir in [&frozen, &live] {
            let _ = std::fs::remove_dir_all(dir);
            std::fs::create_dir_all(dir).expect("dir");
        }
        let _ = orbital_core_base::read_set::declare_immutable_roots(vec![root.clone()]);
        let (inside, outside) = (tiny(&frozen, "tsnap"), tiny(&live, "tctrl"));
        assert_eq!(*declared_traits(&inside, &ReadRecorder::new()).unwrap(), vec!["T".to_string()]);
        assert_eq!(*declared_traits(&outside, &ReadRecorder::new()).unwrap(), vec!["T".to_string()]);
        for path in [&inside, &outside] {
            std::fs::write(path, std::fs::read_to_string(path).unwrap().replace("trait T ->", "trait Renamed ->")).expect("write");
        }
        assert_eq!(*declared_traits(&inside, &ReadRecorder::new()).unwrap(), vec!["T".to_string()], "a file under an immutable root is not read again");
        assert_eq!(*declared_traits(&outside, &ReadRecorder::new()).unwrap(), vec!["Renamed".to_string()], "control: a file outside it is read again");
        for dir in [&frozen, &live] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn a_program_pushed_out_lowers_again_to_the_same_program_and_keeps_its_contract() {
        let dir = std::env::temp_dir().join(format!("orb-live-evict-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let std = minimal_std(&dir);
        let first = tiny(&dir, "evicted-first");
        let before = serde_json::to_value(lower_live_file(&first, &std, &ReadRecorder::new()).expect("lowers")).expect("json");
        for i in 0..LOWERED_PROGRAMS_KEPT + 2 {
            lower_live_file(&tiny(&dir, &format!("evict-{i}")), &std, &ReadRecorder::new()).expect("lowers");
        }
        assert!(live_contract(&first, &std, &ReadRecorder::new()).is_some(), "the contract is still known after its program was pushed out");
        let after = serde_json::to_value(lower_live_file(&first, &std, &ReadRecorder::new()).expect("lowers again")).expect("json");
        assert_eq!(before, after, "lowered again, the program is the same");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_does_not_lower_is_lowered_once_however_many_ask_and_again_once_it_changes() {
        let dir = std::env::temp_dir().join(format!("orb-live-failed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let std = minimal_std(&dir);
        let broken = dir.join("broken.lolo");
        std::fs::write(&broken, "app broken [\n  version: \"1.0.0\",\n]\n\norbital O {\n  trait T -> (((\n}\n").expect("write");
        for _ in 0..50 {
            assert!(live_contract(&broken, &std, &ReadRecorder::new()).is_none(), "a file that does not lower has no contract");
        }
        assert!(lower_live_file(&broken, &std, &ReadRecorder::new()).is_err(), "asking for its program reports the error");
        assert_eq!(lowering_attempts(&broken), 1, "lowered once, however many asked");
        let fixed = tiny(&dir, "fixed");
        std::fs::copy(&fixed, &broken).expect("fix");
        assert!(live_contract(&broken, &std, &ReadRecorder::new()).is_some(), "once it changes it lowers again");
        assert_eq!(lowering_attempts(&broken), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_lowering_in_flight_is_waited_for_not_lowered_again() {
        let dir = std::env::temp_dir().join(format!("orb-live-inflight-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let std = minimal_std(&dir);
        let path = tiny(&dir, "inflight");
        let start = std::sync::Barrier::new(8);
        let answers: Vec<bool> = std::thread::scope(|scope| {
            let askers: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        matches!(live_lowering(&path, &std, true, &ReadRecorder::new()), Ok(LiveLowering::Lowered(Some(_), _)))
                    })
                })
                .collect();
            askers.into_iter().map(|a| a.join().expect("asker")).collect()
        });
        assert!(answers.iter().all(|lowered| *lowered), "every asker gets the program");
        assert_eq!(lowering_attempts(&path), 1, "one lowering, however many asked at once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_fails_to_lower_reports_its_error_to_every_asker() {
        let dir = std::env::temp_dir().join(format!("orb-live-inflight-failed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let std = minimal_std(&dir);
        let broken = dir.join("broken-inflight.lolo");
        std::fs::write(&broken, "app broken [\n  version: \"1.0.0\",\n]\n\norbital O {\n  trait T -> (((\n}\n").expect("write");
        let start = std::sync::Barrier::new(8);
        let answers: Vec<bool> = std::thread::scope(|scope| {
            let askers: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        lower_live_file(&broken, &std, &ReadRecorder::new()).is_err()
                    })
                })
                .collect();
            askers.into_iter().map(|a| a.join().expect("asker")).collect()
        });
        assert!(answers.iter().all(|failed| *failed), "every asker is told it did not lower");
        assert_eq!(lowering_attempts(&broken), 1, "lowered once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn control_a_file_that_lowers_is_also_lowered_once() {
        let dir = std::env::temp_dir().join(format!("orb-live-ok-once-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let std = minimal_std(&dir);
        let ok = tiny(&dir, "lowers-once");
        for _ in 0..20 {
            assert!(live_contract(&ok, &std, &ReadRecorder::new()).is_some());
        }
        assert_eq!(lowering_attempts(&ok), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn behavior_key_from_canonical_and_browse_paths() {
        assert_eq!(
            behavior_key_from_path("std/behaviors/std-modal"),
            "std-modal"
        );
        assert_eq!(behavior_key_from_path("./local/thing.orb"), "thing");
        assert_eq!(
            behavior_key_from_path("@std/ui/core/atoms/std-stats.lolo"),
            "std-stats"
        );
        assert_eq!(
            behavior_key_from_path("@behaviors/app/molecules/app-crud-manager.lolo"),
            "app-crud-manager"
        );
    }
}
