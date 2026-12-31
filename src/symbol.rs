use rustc_hash::FxHashMap;
use std::borrow::Borrow;
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::{OnceLock, RwLock};

// Written by build.rs from the xsh-registry symbol lists alone, so the table is the
// same in every checkout and Forge can store this crate.
include!(concat!(env!("OUT_DIR"), "/preloaded_symbols.rs"));

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Symbol(u32);

impl Symbol {
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq)]
pub struct Name(Symbol);

/// The spelling of a [`Name`].
///
/// Preloaded spellings borrow generated static storage. Dynamic spellings keep
/// their session-owned allocation alive for the duration of the returned value,
/// rather than exposing an unsound `&'static str` from the process interner.
#[derive(Clone, Debug)]
pub enum NameText {
    Preloaded(&'static str),
    Dynamic(std::sync::Arc<str>),
}

impl NameText {
    #[inline]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Preloaded(text) => text,
            Self::Dynamic(text) => text,
        }
    }

    pub(crate) fn into_arc(self) -> std::sync::Arc<str> {
        match self {
            Self::Preloaded(text) => std::sync::Arc::from(text),
            Self::Dynamic(text) => text,
        }
    }
}

impl PartialEq for NameText {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for NameText {}

impl Hash for NameText {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl AsRef<str> for NameText {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<std::path::Path> for NameText {
    fn as_ref(&self) -> &std::path::Path {
        self.as_str().as_ref()
    }
}

impl Borrow<str> for NameText {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl Deref for NameText {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

impl fmt::Display for NameText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl PartialEq<str> for NameText {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for NameText {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<NameText> for str {
    fn eq(&self, other: &NameText) -> bool {
        self == other.as_str()
    }
}

impl PartialEq<NameText> for &str {
    fn eq(&self, other: &NameText) -> bool {
        *self == other.as_str()
    }
}

impl Ord for NameText {
    fn cmp(&self, other: &Self) -> Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl PartialOrd for NameText {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Owns dynamic symbols created while a source program or interactive session
/// is live. Dropping the last clone releases their spellings from the process
/// interner and makes their compact IDs available for a later session.
#[derive(Clone, Debug)]
pub struct SymbolOwner(std::sync::Arc<SymbolOwnerData>);

#[derive(Default)]
struct SymbolOwnerData {
    symbols: RwLock<FxHashMap<Symbol, ()>>,
}

impl fmt::Debug for SymbolOwnerData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SymbolOwnerData").finish_non_exhaustive()
    }
}

impl SymbolOwner {
    pub fn new() -> Self {
        Self(std::sync::Arc::new(SymbolOwnerData::default()))
    }

    pub fn intern(&self, text: &str) -> Name {
        if let Some(symbol) = preloaded_symbol(text) {
            return Name(symbol);
        }
        self.intern_dynamic(text)
    }

    fn intern_dynamic(&self, text: &str) -> Name {
        let mut symbols = self.0.symbols.write().expect("symbol owner poisoned");
        let mut interner = interner().write().expect("symbol interner poisoned");
        let symbol = interner.intern_dynamic(text);
        if let std::collections::hash_map::Entry::Vacant(entry) = symbols.entry(symbol) {
            interner.retain(symbol, self.identity());
            entry.insert(());
        }
        Name(symbol)
    }

    /// Interns a list of spellings while holding the owner and interner locks
    /// once, for an image symbol table read in one pass. Each name has the
    /// same ownership an individual `intern` gives it.
    pub(crate) fn intern_many(&self, texts: &[&str]) -> Vec<Name> {
        let mut symbols = self.0.symbols.write().expect("symbol owner poisoned");
        let mut interner = interner().write().expect("symbol interner poisoned");
        let identity = self.identity();
        texts.iter().map(|text| {
            if let Some(symbol) = preloaded_symbol(text) {
                return Name(symbol);
            }
            let symbol = interner.intern_dynamic(text);
            if let std::collections::hash_map::Entry::Vacant(entry) = symbols.entry(symbol) {
                interner.retain(symbol, identity);
                entry.insert(());
            }
            Name(symbol)
        }).collect()
    }

    pub(crate) fn same_owner(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }

    fn identity(&self) -> usize {
        std::sync::Arc::as_ptr(&self.0) as usize
    }

    fn intern_existing(&self, text: &str, symbol: Symbol) -> Name {
        {
            let owned = self.0.symbols.read().expect("symbol owner poisoned");
            if owned.contains_key(&symbol) {
                let interner = interner().read().expect("symbol interner poisoned");
                if interner.dynamic_entry(symbol).is_some_and(|entry| entry.text.as_ref() == text) {
                    return Name(symbol);
                }
            }
        }
        self.intern_dynamic(text)
    }

    pub fn with_current<R>(&self, work: impl FnOnce() -> R) -> R {
        let _guard = self.enter();
        work()
    }

    pub fn enter(&self) -> SymbolOwnerGuard {
        let previous = ACTIVE_SYMBOL_OWNER.with(|owner| owner.borrow_mut().replace(self.clone()));
        let previous_identity = ACTIVE_SYMBOL_OWNER_ID.with(|owner| owner.replace(self.identity()));
        SymbolOwnerGuard {
            previous,
            previous_identity,
        }
    }

    pub fn current() -> Option<Self> {
        current_symbol_owner()
    }

    pub fn dynamic_stats(&self) -> (usize, usize) {
        let symbols = self.0.symbols.read().expect("symbol owner poisoned");
        let interner = interner().read().expect("symbol interner poisoned");
        let bytes = symbols
            .keys()
            .filter_map(|symbol| interner.dynamic_text_len(*symbol))
            .sum();
        (symbols.len(), bytes)
    }

    pub(crate) fn owns_names(&self, names: &[Name]) -> bool {
        let owned = self.0.symbols.read().expect("symbol owner poisoned");
        names.iter().all(|name| name.is_preloaded() || owned.contains_key(&name.symbol()))
    }
}

/// The spelling of each name of a record whose names `owner` does not all
/// hold, or `None` for a name whose ID may no longer mean the spelling its
/// producer gave it. A name keeps its spelling when it is preloaded, held by
/// `owner`, or live in a slot that has never held another symbol.
pub(crate) fn foreign_spellings(owner: Option<&SymbolOwner>, names: &[Name]) -> Vec<Option<std::sync::Arc<str>>> {
    let owned = owner.map(|owner| owner.0.symbols.read().expect("symbol owner poisoned"));
    let interner = interner().read().expect("symbol interner poisoned");
    names.iter().map(|name| {
        if let Some(text) = name.preloaded_text() {
            return Some(std::sync::Arc::from(text));
        }
        let entry = interner.dynamic_entry(name.symbol())?;
        let held = owned.as_ref().is_some_and(|owned| owned.contains_key(&name.symbol()));
        (held || !entry.recycled).then(|| entry.text.clone())
    }).collect()
}

impl Default for SymbolOwner {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for SymbolOwner {
    fn eq(&self, _other: &Self) -> bool {
        // Owners are lifetime bookkeeping, not program semantics.
        true
    }
}

impl Eq for SymbolOwner {}

impl Drop for SymbolOwnerData {
    fn drop(&mut self) {
        let symbols = self.symbols.get_mut().expect("symbol owner poisoned");
        let mut interner = interner().write().expect("symbol interner poisoned");
        for symbol in symbols.keys().copied() {
            interner.release(symbol);
        }
    }
}

thread_local! {
    static ACTIVE_SYMBOL_OWNER: RefCell<Option<SymbolOwner>> = const { RefCell::new(None) };
    static ACTIVE_SYMBOL_OWNER_ID: Cell<usize> = const { Cell::new(0) };
}

pub struct SymbolOwnerGuard {
    previous: Option<SymbolOwner>,
    previous_identity: usize,
}

impl Drop for SymbolOwnerGuard {
    fn drop(&mut self) {
        ACTIVE_SYMBOL_OWNER.with(|owner| {
            *owner.borrow_mut() = self.previous.take();
        });
        ACTIVE_SYMBOL_OWNER_ID.with(|owner| owner.set(self.previous_identity));
    }
}

fn current_symbol_owner() -> Option<SymbolOwner> {
    ACTIVE_SYMBOL_OWNER.with(|owner| owner.borrow().clone())
}

fn with_current_symbol_owner<R>(work: impl FnOnce(Option<&SymbolOwner>) -> R) -> R {
    ACTIVE_SYMBOL_OWNER.with(|owner| {
        let owner = owner.borrow();
        work(owner.as_ref())
    })
}

fn current_symbol_owner_identity() -> usize {
    ACTIVE_SYMBOL_OWNER_ID.with(Cell::get)
}

impl Name {
    pub const UNKNOWN: Self = Self(Symbol::from_raw(0));
    pub const UNIT: Self = Self(Symbol::from_raw(1));
    pub const ANY: Self = Self(Symbol::from_raw(2));
    pub const NULL: Self = Self(Symbol::from_raw(3));
    pub const BOOL: Self = Self(Symbol::from_raw(4));
    pub const INT: Self = Self(Symbol::from_raw(5));
    pub const UINT: Self = Self(Symbol::from_raw(6));
    pub const FLOAT: Self = Self(Symbol::from_raw(7));
    pub const DURATION: Self = Self(Symbol::from_raw(8));
    pub const STR: Self = Self(Symbol::from_raw(9));
    pub const BYTES: Self = Self(Symbol::from_raw(10));
    pub const DIGEST: Self = Self(Symbol::from_raw(11));
    pub const REGEX: Self = Self(Symbol::from_raw(12));
    pub const PATH: Self = Self(Symbol::from_raw(13));
    pub const MAP: Self = Self(Symbol::from_raw(14));
    pub const MODULE: Self = Self(Symbol::from_raw(15));
    pub const RECORD: Self = Self(Symbol::from_raw(16));
    pub const STATUS: Self = Self(Symbol::from_raw(17));
    pub const ENV_PATH_LIST: Self = Self(Symbol::from_raw(18));
    pub const ERROR: Self = Self(Symbol::from_raw(19));
    pub const PROCESS_ERROR: Self = Self(Symbol::from_raw(20));
    pub const PURE: Self = Self(Symbol::from_raw(21));
    pub const PROC: Self = Self(Symbol::from_raw(22));
    pub const COMMAND: Self = Self(Symbol::from_raw(23));
    pub const PROCESS_HANDLE: Self = Self(Symbol::from_raw(24));
    pub const NET_JOB: Self = Self(Symbol::from_raw(25));
    pub const FS_ROOT: Self = Self(Symbol::from_raw(26));
    pub const FS_LOCK: Self = Self(Symbol::from_raw(27));
    pub const FS_FILE: Self = Self(Symbol::from_raw(28));
    pub const REL_PATH: Self = Self(Symbol::from_raw(30));
    pub const RESULT: Self = Self(Symbol::from_raw(31));
    pub const SHARED_MAP: Self = Self(Symbol::from_raw(39));

    pub(crate) fn lookup_owned(text: &str) -> Option<Self> {
        if let Some(symbol) = preloaded_symbol(text) {
            return Some(Self(symbol));
        }
        with_current_symbol_owner(|owner| {
            let owner = owner?;
            let symbols = owner.0.symbols.read().expect("symbol owner poisoned");
            let interner = interner().read().expect("symbol interner poisoned");
            let symbol = interner.get(text)?;
            symbols.contains_key(&symbol).then_some(Self(symbol))
        })
    }

    /// Looks up a spelling across live owners without retaining it. The
    /// callback must only use the name for comparison while the interner is
    /// read-locked.
    pub(crate) fn with_lookup<R>(text: &str, compare: impl FnOnce(Self) -> R) -> Option<R> {
        if let Some(symbol) = preloaded_symbol(text) {
            return Some(compare(Self(symbol)));
        }
        let interner = interner().read().expect("symbol interner poisoned");
        interner.get(text).map(|symbol| compare(Self(symbol)))
    }

    pub fn intern(text: impl AsRef<str>) -> Self {
        let text = text.as_ref();
        if let Some(symbol) = preloaded_symbol(text) {
            return Self(symbol);
        }
        let existing = {
            let interner = interner().read().expect("symbol interner poisoned");
            interner
                .get(text)
                .map(|symbol| (symbol, interner.sole_owner(symbol)))
        };
        if let Some((symbol, sole_owner)) = existing {
            let current_owner = current_symbol_owner_identity();
            if current_owner == 0 {
                panic!("dynamic symbol `{text}` was interned without a symbol owner");
            }
            if sole_owner == Some(current_owner) {
                return Self(symbol);
            }
            return with_current_symbol_owner(|owner| {
                owner.unwrap_or_else(|| panic!("dynamic symbol `{text}` was interned without a symbol owner"))
                    .intern_existing(text, symbol)
            });
        }
        with_current_symbol_owner(|owner| {
            owner
                .unwrap_or_else(|| {
                    panic!("dynamic symbol `{text}` was interned without a symbol owner")
                })
                .intern_dynamic(text)
        })
    }

    pub const fn from_symbol(symbol: Symbol) -> Self {
        Self(symbol)
    }

    pub fn dotted(namespace: Name, member: Name) -> Self {
        let (namespace, member) = (namespace.as_str(), member.as_str());
        let mut text = String::with_capacity(namespace.as_str().len() + 1 + member.as_str().len());
        text.push_str(namespace.as_str());
        text.push('.');
        text.push_str(member.as_str());
        Self::intern(text)
    }

    pub const fn symbol(self) -> Symbol {
        self.0
    }

    #[inline]
    pub fn as_str(self) -> NameText {
        match self.preloaded_text() {
            Some(text) => NameText::Preloaded(text),
            None => self.dynamic_text(),
        }
    }

    #[inline(never)]
    fn dynamic_text(self) -> NameText {
        with_dynamic_spellings(&[self.0], |spellings| match spellings.shared(self.0) {
            Some(text) => NameText::Dynamic(text.clone()),
            None => NameText::Preloaded(INVALID_SYMBOL),
        })
    }

    /// Read a spelling without copying it into the thread's symbol cache.
    /// The callback holds an interner read guard for dynamic names, so it
    /// must not resolve or intern another name, or recursively traverse values.
    pub(crate) fn with_str<R>(self, read: impl FnOnce(&str) -> R) -> R {
        if let Some(text) = self.preloaded_text() {
            return read(text);
        }
        let interner = interner().read().expect("symbol interner poisoned");
        let text = dynamic_index(self.0)
            .and_then(|index| interner.dynamic.get(index)?.as_ref())
            .map_or(INVALID_SYMBOL, |entry| entry.text.as_ref());
        read(text)
    }

    /// Preloaded spellings are fixed for the process, so reading one never
    /// takes the interner lock that concurrent frontends share.
    #[inline]
    fn preloaded_text(self) -> Option<&'static str> {
        preloaded_text(self.0)
    }

    fn spelled(self, text: &str) -> bool {
        if let Some(own) = self.preloaded_text() {
            return own == text;
        }
        with_dynamic_spellings(&[self.0], |spellings| spellings.text(self.0) == text)
    }

    pub const fn is_builtin(self) -> bool {
        self.0.raw() < CORE_BUILTIN_COUNT
    }

    pub const fn is_preloaded(self) -> bool {
        self.0.raw() < PRELOADED_SYMBOL_COUNT
    }
}

impl PartialEq for Name {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl PartialEq<str> for Name {
    fn eq(&self, other: &str) -> bool {
        self.spelled(other)
    }
}

impl PartialEq<&str> for Name {
    fn eq(&self, other: &&str) -> bool {
        self.spelled(other)
    }
}

impl PartialEq<String> for Name {
    fn eq(&self, other: &String) -> bool {
        self.spelled(other)
    }
}

impl PartialEq<&String> for Name {
    fn eq(&self, other: &&String) -> bool {
        self.spelled(other)
    }
}

impl PartialEq<Name> for String {
    fn eq(&self, other: &Name) -> bool {
        other.spelled(self)
    }
}

impl PartialEq<Name> for &String {
    fn eq(&self, other: &Name) -> bool {
        other.spelled(self)
    }
}

impl PartialEq<Name> for str {
    fn eq(&self, other: &Name) -> bool {
        other.spelled(self)
    }
}

impl PartialEq<Name> for &str {
    fn eq(&self, other: &Name) -> bool {
        other.spelled(self)
    }
}

impl Hash for Name {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl Ord for Name {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        if self == other {
            return Ordering::Equal;
        }
        let ranks = (
            PRELOADED_SYMBOL_RANK.get(self.0.raw() as usize),
            PRELOADED_SYMBOL_RANK.get(other.0.raw() as usize),
        );
        if let (Some(own), Some(theirs)) = ranks {
            return own.cmp(theirs);
        }
        compare_with_dynamic(self.0, other.0)
    }
}

impl PartialOrd for Name {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str().as_str())
    }
}

impl From<Name> for String {
    fn from(value: Name) -> Self {
        value.as_str().to_string()
    }
}

impl From<&Name> for String {
    fn from(value: &Name) -> Self {
        value.as_str().to_string()
    }
}

impl From<&str> for Name {
    fn from(value: &str) -> Self {
        Self::intern(value)
    }
}

impl From<String> for Name {
    fn from(value: String) -> Self {
        Self::intern(value)
    }
}

impl From<&String> for Name {
    fn from(value: &String) -> Self {
        Self::intern(value.as_str())
    }
}

impl From<&Name> for Name {
    fn from(value: &Name) -> Self {
        *value
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct QualifiedName {
    pub namespace: Name,
    pub member: Name,
}

impl QualifiedName {
    pub fn new(namespace: Name, member: Name) -> Self {
        Self { namespace, member }
    }
}

impl fmt::Display for QualifiedName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.namespace, self.member)
    }
}

#[derive(Default)]
struct Interner {
    by_text: FxHashMap<std::sync::Arc<str>, Symbol>,
    dynamic: Vec<Option<DynamicSymbol>>,
    free_dynamic: Vec<u32>,
}

struct DynamicSymbol {
    text: std::sync::Arc<str>,
    owners: usize,
    sole_owner: Option<usize>,
    recycled: bool,
}

impl Interner {
    fn get(&self, text: &str) -> Option<Symbol> {
        self.by_text.get(text).copied()
    }

    fn intern_dynamic(&mut self, text: &str) -> Symbol {
        if let Some(symbol) = self.get(text) {
            return symbol;
        }
        let text: std::sync::Arc<str> = text.into();
        let recycled = self.free_dynamic.last().is_some();
        let index = self.free_dynamic.pop().unwrap_or_else(|| {
            u32::try_from(self.dynamic.len()).expect("too many dynamic symbols")
        });
        let symbol = Symbol::from_raw(
            PRELOADED_SYMBOL_COUNT
                .checked_add(index)
                .expect("too many symbols"),
        );
        let entry = DynamicSymbol {
            text: text.clone(),
            owners: 0,
            sole_owner: None,
            recycled,
        };
        if let Some(slot) = self.dynamic.get_mut(index as usize) {
            debug_assert!(slot.is_none(), "reused dynamic symbol slot was still live");
            *slot = Some(entry);
        } else {
            debug_assert_eq!(index as usize, self.dynamic.len());
            self.dynamic.push(Some(entry));
        }
        self.by_text.insert(text, symbol);
        symbol
    }

    fn retain(&mut self, symbol: Symbol, owner: usize) {
        let entry = self.dynamic_entry_mut(symbol).expect("retaining an unallocated dynamic symbol");
        if entry.owners == 0 {
            entry.sole_owner = Some(owner);
        } else if entry.sole_owner != Some(owner) {
            entry.sole_owner = None;
        }
        entry.owners = entry
            .owners
            .checked_add(1)
            .expect("too many owners for dynamic symbol");
    }

    fn release(&mut self, symbol: Symbol) {
        let Some(index) = dynamic_index(symbol) else {
            return;
        };
        let Some(entry) = self.dynamic.get_mut(index) else {
            return;
        };
        let Some(entry) = entry.as_mut() else {
            return;
        };
        entry.owners = entry
            .owners
            .checked_sub(1)
            .expect("dynamic symbol owner count underflow");
        if entry.owners != 0 {
            return;
        }
        let text = entry.text.clone();
        RELEASED_DYNAMIC_SLOTS.fetch_add(1, AtomicOrdering::Release);
        self.dynamic[index] = None;
        self.by_text.remove(text.as_ref());
        self.free_dynamic
            .push(u32::try_from(index).expect("dynamic symbol index exceeded u32"));
    }

    fn dynamic_entry_mut(&mut self, symbol: Symbol) -> Option<&mut DynamicSymbol> {
        self.dynamic.get_mut(dynamic_index(symbol)?)?.as_mut()
    }

    fn dynamic_entry(&self, symbol: Symbol) -> Option<&DynamicSymbol> {
        self.dynamic.get(dynamic_index(symbol)?)?.as_ref()
    }

    fn dynamic_text_len(&self, symbol: Symbol) -> Option<usize> {
        self.dynamic_entry(symbol).map(|entry| entry.text.len())
    }

    fn sole_owner(&self, symbol: Symbol) -> Option<usize> {
        self.dynamic_entry(symbol)?.sole_owner
    }
}

#[inline]
fn symbol_is_preloaded(symbol: Symbol) -> bool {
    symbol.raw() < PRELOADED_SYMBOL_COUNT
}

#[inline]
fn dynamic_index(symbol: Symbol) -> Option<usize> {
    symbol
        .raw()
        .checked_sub(PRELOADED_SYMBOL_COUNT)
        .map(|index| index as usize)
}

/// What a symbol that names no live spelling resolves to.
const INVALID_SYMBOL: &str = "<invalid-symbol>";

/// Counts dynamic symbol slots returned to the interner. A slot's spelling is
/// fixed between two releases, so a spelling read at one count stays valid for
/// every live symbol until the count changes.
static RELEASED_DYNAMIC_SLOTS: AtomicU64 = AtomicU64::new(0);

/// This thread's copies of dynamic spellings. Frontend workers resolve names
/// constantly; reading a private copy keeps them off the interner lock and off
/// reference counts that every thread would otherwise share.
struct DynamicSpellings {
    released_slots: u64,
    by_slot: Vec<Option<std::sync::Arc<str>>>,
}

impl DynamicSpellings {
    /// The spelling of a live symbol that `load` was given.
    fn shared(&self, symbol: Symbol) -> Option<&std::sync::Arc<str>> {
        dynamic_index(symbol)
            .and_then(|index| self.by_slot.get(index))
            .and_then(Option::as_ref)
    }

    fn text(&self, symbol: Symbol) -> &str {
        self.shared(symbol).map_or(INVALID_SYMBOL, |text| text)
    }

    fn bytes(&self, symbol: Symbol) -> &[u8] {
        match preloaded_bytes(symbol) {
            Some(bytes) => bytes,
            None => self.text(symbol).as_bytes(),
        }
    }

    /// The order of two spellings when this copy already holds both and
    /// predates no release; `None` when a load is needed first.
    #[inline]
    fn order_if_covered(&self, left: Symbol, right: Symbol) -> Option<Ordering> {
        if self.released_slots != RELEASED_DYNAMIC_SLOTS.load(AtomicOrdering::Acquire) {
            return None;
        }
        let left = match preloaded_bytes(left) {
            Some(bytes) => bytes,
            None => self.shared(left)?.as_bytes(),
        };
        let right = match preloaded_bytes(right) {
            Some(bytes) => bytes,
            None => self.shared(right)?.as_bytes(),
        };
        Some(compare_spellings(left, right))
    }

    /// Whether every symbol of `symbols` reads from this copy without a load:
    /// the copy predates no release and holds each dynamic spelling.
    fn covers(&self, symbols: &[Symbol]) -> bool {
        self.released_slots == RELEASED_DYNAMIC_SLOTS.load(AtomicOrdering::Acquire)
            && symbols
                .iter()
                .all(|symbol| symbol_is_preloaded(*symbol) || self.shared(*symbol).is_some())
    }

    /// Drop every copy made before the most recent slot release, then copy
    /// the spellings of `symbols` that are missing. A symbol whose slot is
    /// empty is never recorded, because a later symbol may fill that slot
    /// without any release.
    fn load(&mut self, symbols: &[Symbol]) {
        if self.covers(symbols) {
            return;
        }
        // A release needs the write lock, so the count cannot change while
        // these spellings are read.
        let interner = interner().read().expect("symbol interner poisoned");
        let released_slots = RELEASED_DYNAMIC_SLOTS.load(AtomicOrdering::Acquire);
        if self.released_slots != released_slots {
            self.by_slot.clear();
            self.released_slots = released_slots;
        }
        for symbol in symbols {
            let Some((index, text)) = dynamic_index(*symbol)
                .and_then(|index| Some((index, interner.dynamic.get(index)?.as_ref()?)))
                .map(|(index, entry)| (index, &entry.text))
            else {
                continue;
            };
            if self.by_slot.len() <= index {
                self.by_slot.resize(index + 1, None);
            }
            if self.by_slot[index].is_none() {
                self.by_slot[index] = Some(text.as_ref().into());
            }
        }
    }
}

thread_local! {
    static DYNAMIC_SPELLINGS: RefCell<DynamicSpellings> = const {
        RefCell::new(DynamicSpellings {
            released_slots: 0,
            by_slot: Vec::new(),
        })
    };
}

/// Byte-lexicographic order, equal to `<[u8]>::cmp`, without a call into
/// `memcmp` for the short spellings that dominate.
#[inline]
fn compare_spellings(left: &[u8], right: &[u8]) -> Ordering {
    let shared = left.len().min(right.len());
    let (left_head, right_head) = (&left[..shared], &right[..shared]);
    let mut at = 0;
    while at + 8 <= shared {
        let own = u64::from_be_bytes(left_head[at..at + 8].try_into().expect("eight bytes"));
        let theirs = u64::from_be_bytes(right_head[at..at + 8].try_into().expect("eight bytes"));
        if own != theirs {
            return own.cmp(&theirs);
        }
        at += 8;
    }
    while at < shared {
        if left_head[at] != right_head[at] {
            return left_head[at].cmp(&right_head[at]);
        }
        at += 1;
    }
    left.len().cmp(&right.len())
}

/// The order of two spellings of which at least one is dynamic.
fn compare_with_dynamic(left: Symbol, right: Symbol) -> Ordering {
    if let Ok(Some(order)) =
        DYNAMIC_SPELLINGS.try_with(|cell| cell.borrow().order_if_covered(left, right))
    {
        return order;
    }
    with_dynamic_spellings(&[left, right], |spellings| {
        compare_spellings(spellings.bytes(left), spellings.bytes(right))
    })
}

/// Read the spellings of `symbols`; preloaded symbols need no copy. `read`
/// must not resolve a name.
fn with_dynamic_spellings<R>(symbols: &[Symbol], read: impl FnOnce(&DynamicSpellings) -> R) -> R {
    let mut read = Some(read);
    let mut read_loaded = |cell: &RefCell<DynamicSpellings>| {
        let read = read.take().expect("spellings are read once");
        {
            let spellings = cell.borrow();
            if spellings.covers(symbols) {
                return read(&spellings);
            }
        }
        let mut spellings = cell.borrow_mut();
        spellings.load(symbols);
        read(&spellings)
    };
    match DYNAMIC_SPELLINGS.try_with(|cell| read_loaded(cell)) {
        Ok(value) => value,
        // A thread that is exiting has already dropped its copies.
        Err(_) => read_loaded(&RefCell::new(DynamicSpellings {
            released_slots: 0,
            by_slot: Vec::new(),
        })),
    }
}

fn preloaded_symbol(text: &str) -> Option<Symbol> {
    const MASK: usize = PRELOADED_SYMBOL_TABLE.len() - 1;
    let mut slot = spelling_hash(text.as_bytes()) as usize & MASK;
    loop {
        let entry = PRELOADED_SYMBOL_TABLE[slot];
        if entry == PRELOADED_TABLE_EMPTY {
            return None;
        }
        let symbol = Symbol::from_raw(u32::from(entry));
        if preloaded_text(symbol) == Some(text) {
            return Some(symbol);
        }
        slot = (slot + 1) & MASK;
    }
}

/// Makes room for `additional` more dynamic names so none of them can resize the
/// interner's text table. A diagnostic run calls this before it starts counting,
/// which keeps a one-off table doubling out of the traffic it reports.
pub fn reserve_dynamic_symbols(additional: usize) {
    let mut interner = interner().write().expect("symbol interner poisoned");
    interner.by_text.reserve(additional);
}

fn interner() -> &'static RwLock<Interner> {
    static INTERNER: OnceLock<RwLock<Interner>> = OnceLock::new();
    INTERNER.get_or_init(|| RwLock::new(Interner::default()))
}

/// Count and retained backing bytes for live dynamic symbols.
pub fn dynamic_symbol_stats() -> (usize, usize) {
    let interner = interner().read().expect("symbol interner poisoned");
    let count = interner.dynamic.iter().flatten().count();
    let bytes = interner
        .dynamic
        .iter()
        .flatten()
        .map(|entry| entry.text.len())
        .sum::<usize>()
        + interner.dynamic.capacity() * std::mem::size_of::<Option<DynamicSymbol>>()
        + interner.by_text.capacity() * std::mem::size_of::<(std::sync::Arc<str>, Symbol)>()
        + interner.free_dynamic.capacity() * std::mem::size_of::<u32>();
    (count, bytes)
}

#[inline]
fn preloaded_text(symbol: Symbol) -> Option<&'static str> {
    let (start, len) = *PRELOADED_SYMBOL_RANGES.get(symbol.raw() as usize)?;
    let start = start as usize;
    PRELOADED_SYMBOL_STR.get(start..start + len as usize)
}

fn preloaded_bytes(symbol: Symbol) -> Option<&'static [u8]> {
    let (start, len) = *PRELOADED_SYMBOL_RANGES.get(symbol.raw() as usize)?;
    let start = start as usize;
    PRELOADED_SYMBOL_STR.as_bytes().get(start..start + len as usize)
}

#[cfg(test)]
mod tests {
    use super::{Interner, Name, Symbol, SymbolOwner, PRELOADED_SYMBOL_COUNT, interner, preloaded_symbol, compare_spellings};
    use crate::modules::api_spec;
    use crate::sema::records::record_schemas;
    use crate::sema::types::Type;
    use xsh_registry::types::BUILTIN_TYPE_NAMES;
    use xsh_registry::{CORE_BUILTIN_SYMBOLS, FIXED_SEMANTIC_SYMBOLS};

    fn with_isolated_interner(test: &str, run: impl FnOnce()) {
        const CHILD_TEST: &str = "XSH_ISOLATED_SYMBOL_TEST";
        if std::env::var(CHILD_TEST).as_deref() == Ok(test) {
            run();
            return;
        }
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture"])
            .env(CHILD_TEST, test)
            .output().unwrap();
        let output = String::from_utf8_lossy(&child.stdout);
        assert!(child.status.success() && output.contains("1 passed"),
            "{output}{}", String::from_utf8_lossy(&child.stderr));
    }

    #[test]
    fn shaped_record_cannot_claim_a_released_key() {
        with_isolated_interner(concat!(module_path!(), "::shaped_record_cannot_claim_a_released_key").trim_start_matches("xsh::"), || {
            use crate::runtime::value::{RecordMap, Value};

            let producer = SymbolOwner::new();
            let stale = producer.intern("lane63_released_shape_key");
            drop(producer);
            assert_eq!(interner().read().unwrap().get("lane63_released_shape_key"), None);

            let consumer = SymbolOwner::new();
            let rejected_vacant_slot = consumer.with_current(|| {
                RecordMap::try_from_name_values(vec![(stale, Value::Int(7))]).is_err()
            });
            let invalid = consumer.with_current(|| RecordMap::from_name_values(vec![(stale, Value::Int(7))]));
            let recorded_vacant_slot = consumer.dynamic_stats().0 != 0;

            let other = SymbolOwner::new();
            let replacement = other.intern("lane63_reused_shape_key");
            assert_eq!(replacement, stale, "the isolated interner reuses the released slot");
            let forged_match = |record: &RecordMap| record.get("lane63_reused_shape_key").is_some()
                || record.get_name(replacement).is_some()
                || record.keys().any(|key| key == "lane63_reused_shape_key" || key == "lane63_released_shape_key");
            let rejected_after_reuse = consumer.with_current(|| {
                RecordMap::try_from_name_values(vec![(stale, Value::Int(8))]).is_err()
            });
            let late = consumer.with_current(|| RecordMap::from_name_values(vec![(stale, Value::Int(8))]));
            let forged = forged_match(&invalid) || forged_match(&late);
            let marked = [&invalid, &late].iter().all(|record| record.keys().eq([format!("<invalid-symbol:{}>", stale.symbol().raw()).as_str()]));
            let recorded_reused_slot = consumer.dynamic_stats().0 != 0;
            drop(late);
            drop(invalid);
            drop(consumer);

            assert_eq!(
                (rejected_vacant_slot, recorded_vacant_slot, forged, marked, rejected_after_reuse, recorded_reused_slot,
                 interner().read().unwrap().get("lane63_reused_shape_key")),
                (true, false, false, true, true, false, Some(replacement.symbol())),
            );
        });
    }

    #[test]
    fn record_from_a_live_foreign_owner_keeps_its_spellings() {
        with_isolated_interner(concat!(module_path!(), "::record_from_a_live_foreign_owner_keeps_its_spellings").trim_start_matches("xsh::"), || {
            use crate::runtime::value::{RecordMap, Value};

            let producer = SymbolOwner::new();
            let field = producer.intern("lane70_producer_only_field");
            let consumer = SymbolOwner::new();
            let shared = consumer.with_current(|| Name::intern("lane70_shared_field"));
            producer.with_current(|| Name::intern("lane70_shared_field"));
            let record = consumer.with_current(|| RecordMap::try_from_name_values(vec![
                (field, Value::Int(70)), (shared, Value::Int(71)), (Name::INT, Value::Int(72)),
            ])).expect("a live slot that never held another symbol keeps its spelling");
            drop(producer);

            assert_eq!(record.get("lane70_producer_only_field"), Some(&Value::Int(70)));
            assert_eq!(record.get("lane70_shared_field"), Some(&Value::Int(71)));
            assert_eq!(record.get(Name::INT.as_str().as_str()), Some(&Value::Int(72)));
            assert_eq!(record.keys().collect::<Vec<_>>(), ["Int", "lane70_producer_only_field", "lane70_shared_field"]);
            assert_eq!(consumer.dynamic_stats().0, 1, "the consumer keeps only the name it interned itself");
        });
    }

    #[test]
    fn foreign_owner_interning_survives_observed_slot_reuse() {
        with_isolated_interner(concat!(module_path!(), "::foreign_owner_interning_survives_observed_slot_reuse").trim_start_matches("xsh::"), || {
            let producer = SymbolOwner::new();
            let observed = producer.intern("lane63_foreign_spelling").symbol();
            assert_eq!(interner().read().unwrap().get("lane63_foreign_spelling"), Some(observed));

            let consumer = SymbolOwner::new();
            let replacement = std::thread::scope(|scope| {
                scope.spawn(|| {
                    drop(producer);
                    consumer.intern("lane63_replacement_spelling")
                }).join().unwrap()
            });
            assert_eq!(replacement.symbol(), observed);

            let resumed = consumer.intern_existing("lane63_foreign_spelling", observed);
            assert_eq!(resumed.as_str(), "lane63_foreign_spelling");
            assert_eq!(resumed, consumer.intern("lane63_foreign_spelling"));
            assert_ne!(resumed, replacement);
        });
    }

    #[test]
    fn name_order_matches_spelling_for_preloaded_and_dynamic_symbols() {
        let owner = SymbolOwner::new();
        let mut names: Vec<_> = (0..PRELOADED_SYMBOL_COUNT)
            .map(|raw| Name::from_symbol(Symbol::from_raw(raw)))
            .collect();
        names.extend(
            [
                "", "A dynamic", "Int_", "In", "Intx", "Z", "z", "zz_dynamic", "pre", "prefix",
                "prefix_longer", "préfix", "préfixe", "é_dynamic", "日本", "日本語", "🦀_dynamic",
                "\u{10ffff}",
            ]
            .into_iter()
            .map(|text| owner.intern(text)),
        );
        owner.with_current(|| {
            for name in &names {
                assert_eq!(Name::intern(name.as_str().as_str()), *name);
            }
        });
        let spellings: Vec<_> = names.iter().map(|name| name.as_str()).collect();
        for (i, left) in names.iter().enumerate() {
            for (j, right) in names.iter().enumerate() {
                assert_eq!(left.cmp(right), spellings[i].cmp(&spellings[j]), "{left} vs {right}");
            }
        }
    }

    #[test]
    fn spelling_comparison_equals_slice_order() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 33) as usize
        };
        let alphabet = [0u8, 1, b'a', b'b', 0x7f, 0xc3, 0xff];
        let mut samples: Vec<Vec<u8>> = vec![Vec::new()];
        for _ in 0..400 {
            let len = next() % 21;
            let mut bytes: Vec<u8> = (0..len).map(|_| alphabet[next() % alphabet.len()]).collect();
            samples.push(bytes.clone());
            bytes.truncate(next() % (len + 1));
            samples.push(bytes);
        }
        for left in &samples {
            for right in &samples {
                assert_eq!(compare_spellings(left, right), left.cmp(right), "{left:?} vs {right:?}");
            }
        }
    }

    #[test]
    fn preloaded_lookup_finds_exactly_the_preloaded_spellings() {
        let owner = SymbolOwner::new();
        let mut spellings = std::collections::BTreeSet::new();
        for raw in 0..PRELOADED_SYMBOL_COUNT {
            let symbol = Symbol::from_raw(raw);
            let text = Name::from_symbol(symbol).as_str();
            assert_eq!(preloaded_symbol(text.as_str()), Some(symbol), "{text}");
            assert_eq!(owner.intern(text.as_str()).symbol(), symbol);
            spellings.insert(text);
        }
        assert_eq!(owner.dynamic_stats(), (0, 0));
        for raw in (0..PRELOADED_SYMBOL_COUNT).step_by(7) {
            let text = Name::from_symbol(Symbol::from_raw(raw)).as_str();
            for probe in [format!("{text}_"), format!("_{text}"), text.chars().skip(1).collect()] {
                assert_eq!(
                    preloaded_symbol(&probe).is_some(),
                    spellings.contains(probe.as_str()),
                    "{probe}"
                );
            }
        }
        assert_eq!(preloaded_symbol(""), None);
        assert_eq!(preloaded_symbol("not_a_preloaded_symbol_spelling"), None);
    }

    #[test]
    fn builtin_symbols_are_stable() {
        assert_eq!(Name::RESULT, Name::intern("Result"));
        assert_eq!(Name::RESULT.as_str(), "Result");
        assert_eq!(Name::FS_ROOT, Name::intern("FsRoot"));
        assert_eq!(Name::FS_ROOT.as_str(), "FsRoot");
        assert!(Name::FS_ROOT.is_builtin());
        assert_eq!(Name::FS_LOCK, Name::intern("FsLock"));
        assert_eq!(Name::FS_LOCK.as_str(), "FsLock");
        assert!(Name::FS_LOCK.is_builtin());
        assert_eq!(Name::FS_FILE, Name::intern("FsFile"));
        assert_eq!(Name::FS_FILE.as_str(), "FsFile");
        assert!(Name::FS_FILE.is_builtin());
        assert_eq!(Name::REL_PATH, Name::intern("RelPath"));
        assert_eq!(Name::REL_PATH.as_str(), "RelPath");
        assert!(Name::REL_PATH.is_builtin());
        assert_eq!(Name::INT, Name::intern("Int"));
        assert_eq!(Name::INT.as_str(), "Int");
        assert!(Name::INT.is_builtin());
        assert!(Name::INT.is_preloaded());
        assert_eq!(
            CORE_BUILTIN_SYMBOLS[Name::INT.symbol().raw() as usize],
            "Int"
        );
        assert_eq!(
            Name::RESULT.symbol().raw() as usize,
            31
        );
        assert_eq!(Name::intern("SqliteDb").symbol().raw() as usize, 32);
        assert_eq!(Name::SHARED_MAP, Name::intern("SharedMap"));
        assert_eq!(Name::SHARED_MAP.as_str(), "SharedMap");
        assert!(Name::SHARED_MAP.is_builtin());
        assert_eq!(Name::SHARED_MAP.symbol().raw() as usize, 39);
        assert_eq!(CORE_BUILTIN_SYMBOLS.len(), 40);
    }

    #[test]
    fn reserved_dynamic_names_never_regrow_the_text_table() {
        let mut interner = Interner::default();
        interner.by_text.reserve(2048);
        let capacity = interner.by_text.capacity();
        for index in 0..2048 {
            interner.intern_dynamic(&format!("reserve_probe_{index}"));
        }
        assert_eq!(interner.by_text.capacity(), capacity);
    }

    #[test]
    fn dynamic_symbols_round_trip() {
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let first = Name::intern("demo_dynamic_name");
            let second = Name::intern("demo_dynamic_name");
            let other = Name::intern("other_dynamic_name");
            assert_eq!(first, second);
            assert_ne!(first, other);
            assert_eq!(first.as_str(), "demo_dynamic_name");
            assert!(!first.is_preloaded());
        });
    }

    #[test]
    fn owned_lookup_never_enrolls_foreign_or_missing_names() {
        let program = SymbolOwner::new();
        let foreign = SymbolOwner::new();
        let owned = program.intern("lookup_owned_program_field");
        foreign.intern("lookup_owned_foreign_field");
        program.with_current(|| {
            let before = program.dynamic_stats();
            assert_eq!(Name::lookup_owned("Int"), Some(Name::INT));
            assert_eq!(Name::lookup_owned("lookup_owned_program_field"), Some(owned));
            assert_eq!(Name::lookup_owned("lookup_owned_foreign_field"), None);
            assert_eq!(Name::lookup_owned("lookup_owned_missing_field"), None);
            assert_eq!(program.dynamic_stats(), before);
        });
        drop(foreign);
        assert!(interner().read().unwrap().get("lookup_owned_foreign_field").is_none());
        assert_eq!(Name::lookup_owned("lookup_owned_program_field"), None);
        assert_eq!(Name::lookup_owned("Int"), Some(Name::INT));
    }

    // A thread keeps copies of the spellings it resolved; a slot that a later
    // owner reuses must resolve to the later spelling, including right after
    // the stale name itself was resolved.
    #[test]
    fn reused_dynamic_slots_resolve_to_their_current_spelling() {
        for round in 0..64 {
            let earlier = format!("xsh_slot_reuse_earlier_{round}");
            let later = format!("xsh_slot_reuse_later_{round}");
            let earlier_owner = SymbolOwner::new();
            let stale = earlier_owner.with_current(|| Name::intern(&earlier));
            assert_eq!(stale.as_str(), earlier.as_str());
            drop(earlier_owner);
            let _ = stale.as_str();
            let later_owner = SymbolOwner::new();
            later_owner.with_current(|| {
                let name = Name::intern(&later);
                assert_eq!(name.as_str(), later.as_str());
                assert!(name == later.as_str());
                assert_eq!(name.cmp(&Name::INT), later.as_str().cmp("Int"));
                assert_eq!(
                    std::thread::scope(|scope| {
                        scope.spawn(|| name.as_str().to_string()).join().unwrap()
                    }),
                    later
                );
            });
        }
    }

    #[test]
    fn oversized_dynamic_symbols_round_trip() {
        let text = "x".repeat(20 * 1024);
        let owner = SymbolOwner::new();
        owner.with_current(|| {
            let name = Name::intern(&text);
            assert_eq!(name.as_str(), text.as_str());
        });
    }

    #[test]
    fn nested_symbol_owner_scope_restores_parent() {
        let outer = SymbolOwner::new();
        let inner = SymbolOwner::new();
        outer.with_current(|| {
            Name::intern("symbol_owner_outer_before");
            inner.with_current(|| {
                Name::intern("symbol_owner_inner");
            });
            Name::intern("symbol_owner_outer_after");
        });
        assert_eq!(outer.dynamic_stats().0, 2);
        assert_eq!(inner.dynamic_stats().0, 1);
    }

    #[test]
    fn dynamic_symbols_return_to_a_stable_plateau_after_owner_drop() {
        let mut local = Interner::default();
        for index in 0..8 {
            let text = format!("session_symbol_{index}");
            let symbol = local.intern_dynamic(&text);
            local.retain(symbol, 0);
            local.release(symbol);
            assert!(local.get(&text).is_none());
            assert_eq!(local.dynamic.len(), 1);
            assert_eq!(local.free_dynamic, vec![0]);
        }

        let text = "phase_eight_owner_drop_probe";
        {
            let owner = SymbolOwner::new();
            owner.with_current(|| {
                let _ = Name::intern(text);
            });
        }
        assert!(
            interner()
                .read()
                .expect("symbol interner poisoned")
                .get(text)
                .is_none()
        );
    }

    #[test]
    fn concurrent_owners_retain_dynamic_symbols_before_their_slots_can_be_reused() {
        const WORKERS: usize = 8;
        const ROUNDS: usize = 32;
        let text = "phase_eight_concurrent_owner_probe";

        for _ in 0..ROUNDS {
            let barrier = std::sync::Arc::new(std::sync::Barrier::new(WORKERS));
            std::thread::scope(|scope| {
                for _ in 0..WORKERS {
                    let barrier = std::sync::Arc::clone(&barrier);
                    scope.spawn(move || {
                        let owner = SymbolOwner::new();
                        barrier.wait();
                        owner.with_current(|| {
                            let name = Name::intern(text);
                            assert_eq!(name.as_str(), text);
                        });
                    });
                }
            });
            assert!(
                interner()
                    .read()
                    .expect("symbol interner poisoned")
                    .get(text)
                    .is_none()
            );
        }
    }

    #[test]
    fn preloaded_symbols_cover_standard_api_registry() {
        let spec = api_spec();
        for (module_name, module) in spec.module_entries() {
            assert_preloaded(module_name);
            for function in &module.functions {
                assert_preloaded(function.name);
                for overload in &function.overloads {
                    for param in &overload.params {
                        assert_preloaded(param.name);
                    }
                }
            }
        }
        for (_receiver, methods) in spec.method_entries() {
            for method in methods {
                assert_preloaded(method.name);
                for overload in &method.overloads {
                    for param in &overload.sig.params {
                        assert_preloaded(param.name);
                    }
                }
            }
        }
    }

    #[test]
    fn preloaded_symbols_cover_standard_record_registry() {
        for (schema, ty) in record_schemas() {
            assert_preloaded(schema);
            assert_record_type_fields_preloaded(&ty);
        }
    }

    #[test]
    fn preloaded_symbols_cover_builtin_checker_names() {
        for name in FIXED_SEMANTIC_SYMBOLS {
            assert_preloaded(name);
        }
        for name in BUILTIN_TYPE_NAMES {
            assert_preloaded(name.as_str());
        }
        for family in xsh_registry::errors::builtin_error_families() {
            assert_preloaded(family.name);
            for field in family.fields {
                assert_preloaded(field.name);
            }
            for variant in family.variants {
                assert_preloaded(variant.name);
            }
        }
        for facet in xsh_registry::errors::ErrorFacet::ALL {
            assert_preloaded(facet.name());
        }
    }

    fn assert_preloaded(name: &str) {
        let interned = Name::intern(name);
        assert!(
            interned.is_preloaded(),
            "`{name}` was not in the generated preloaded symbol table"
        );
    }

    fn assert_record_type_fields_preloaded(ty: &Type) {
        match ty {
            Type::Record(fields) => {
                for (name, ty) in fields.iter() {
                    assert!(
                        name.is_preloaded(),
                        "`{name}` was not in the generated preloaded symbol table"
                    );
                    assert_record_type_fields_preloaded(ty);
                }
            }
            Type::List(inner) | Type::Stream(inner) | Type::Optional(inner) | Type::Set(inner) => {
                assert_record_type_fields_preloaded(inner)
            }
            Type::Map(key, value) => {
                assert_record_type_fields_preloaded(key);
                assert_record_type_fields_preloaded(value);
            }
            Type::Result(ok, err) => {
                assert_record_type_fields_preloaded(ok);
                assert_record_type_fields_preloaded(err);
            }
            _ => {}
        }
    }
}
