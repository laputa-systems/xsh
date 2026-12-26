pub use crate::map_key::{MapKey, MapKeyRef};
mod error_cause;
mod resource_values;
pub use error_cause::ErrorCause;

use crate::runtime::process::{AcceptedExitCodes, ProcessStatus};
use crate::source::Span;
use crate::symbol::{Name, NameText, QualifiedName, SymbolOwner};
use rustc_hash::FxHashMap;
use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};
use xsh_registry::errors::ErrorFacet;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordShape {
    data: Arc<RecordShapeData>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct RecordShapeData {
    names: Box<[Name]>,
    texts: Box<[NameText]>,
    symbols: Option<SymbolOwner>,
}

impl RecordShapeData {
    fn field_index(&self, key: Name) -> Option<usize> {
        self.names.iter().position(|field| *field == key)
    }
}

#[derive(Default)]
struct RuntimeRecordShapes {
    preloaded: FxHashMap<Box<[Name]>, Arc<RecordShapeData>>,
    dynamic: FxHashMap<Box<[Name]>, Weak<RecordShapeData>>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RuntimeShapeStats {
    pub hits: usize,
    pub misses: usize,
    pub live_shapes: usize,
}

static RUNTIME_SHAPE_HITS: AtomicUsize = AtomicUsize::new(0);
static RUNTIME_SHAPE_MISSES: AtomicUsize = AtomicUsize::new(0);
const MAX_DYNAMIC_RECORD_SHAPES: usize = 256;

impl RecordShape {
    pub fn new(fields: Vec<Arc<str>>) -> Self {
        let names = fields
            .iter()
            .map(|field| Name::intern(field.as_ref()))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self {
            data: intern_record_shape(names)
                .unwrap_or_else(|names| make_record_shape(names, SymbolOwner::current())),
        }
    }
}

fn runtime_record_shapes() -> &'static RwLock<RuntimeRecordShapes> {
    static SHAPES: OnceLock<RwLock<RuntimeRecordShapes>> = OnceLock::new();
    SHAPES.get_or_init(|| RwLock::new(RuntimeRecordShapes::default()))
}

fn make_record_shape(fields: Box<[Name]>, symbols: Option<SymbolOwner>) -> Arc<RecordShapeData> {
    let texts = fields.iter().map(|name| name.as_str()).collect();
    Arc::new(RecordShapeData {
        names: fields,
        texts,
        symbols,
    })
}

/// Returns the names unchanged when the active symbol owner does not hold
/// every dynamic one.
#[inline]
fn intern_record_shape(fields: Box<[Name]>) -> Result<Arc<RecordShapeData>, Box<[Name]>> {
    if fields.iter().all(|name| name.is_preloaded()) {
        return Ok(intern_preloaded_record_shape(fields));
    }
    intern_dynamic_record_shape(fields)
}

#[inline]
fn intern_preloaded_record_shape(fields: Box<[Name]>) -> Arc<RecordShapeData> {
    let shapes = runtime_record_shapes();
    if let Some(shape) = shapes
        .read()
        .expect("runtime record shape interner poisoned")
        .preloaded
        .get(fields.as_ref())
    {
        RUNTIME_SHAPE_HITS.fetch_add(1, Ordering::Relaxed);
        return Arc::clone(shape);
    }

    let mut shapes = shapes
        .write()
        .expect("runtime record shape interner poisoned");
    if let Some(shape) = shapes.preloaded.get(fields.as_ref()) {
        RUNTIME_SHAPE_HITS.fetch_add(1, Ordering::Relaxed);
        return Arc::clone(shape);
    }
    RUNTIME_SHAPE_MISSES.fetch_add(1, Ordering::Relaxed);
    let shape = make_record_shape(fields.clone(), None);
    shapes.preloaded.insert(fields, Arc::clone(&shape));
    shape
}

fn intern_dynamic_record_shape(fields: Box<[Name]>) -> Result<Arc<RecordShapeData>, Box<[Name]>> {
    let Some(symbols) = SymbolOwner::current().filter(|symbols| symbols.owns_names(&fields)) else {
        return Err(fields);
    };
    let shapes = runtime_record_shapes();
    if let Some(shape) = shapes
        .read()
        .expect("runtime record shape interner poisoned")
        .dynamic
        .get(fields.as_ref())
        .and_then(Weak::upgrade)
    {
        RUNTIME_SHAPE_HITS.fetch_add(1, Ordering::Relaxed);
        return Ok(shape);
    }
    let mut shapes = shapes
        .write()
        .expect("runtime record shape interner poisoned");
    if let Some(shape) = shapes.dynamic.get(fields.as_ref()).and_then(Weak::upgrade) {
        RUNTIME_SHAPE_HITS.fetch_add(1, Ordering::Relaxed);
        return Ok(shape);
    }
    RUNTIME_SHAPE_MISSES.fetch_add(1, Ordering::Relaxed);
    shapes.dynamic.remove(fields.as_ref());
    if shapes.dynamic.len() >= MAX_DYNAMIC_RECORD_SHAPES {
        shapes.dynamic.retain(|_, shape| shape.strong_count() != 0);
    }
    let shape = make_record_shape(fields.clone(), Some(symbols));
    if shapes.dynamic.len() < MAX_DYNAMIC_RECORD_SHAPES {
        shapes.dynamic.insert(fields, Arc::downgrade(&shape));
    }
    Ok(shape)
}

#[inline]
fn unique_sorted_fields(mut fields: Vec<(Name, Value)>) -> (Box<[Name]>, Vec<Value>) {
    fields.sort_by_key(|(name, _)| *name);
    collect_sorted_fields(fields.into_iter())
}

#[inline]
fn collect_sorted_fields(fields: impl ExactSizeIterator<Item = (Name, Value)>) -> (Box<[Name]>, Vec<Value>) {
    let mut names = Vec::with_capacity(fields.len());
    let mut values = Vec::with_capacity(fields.len());
    for (name, value) in fields {
        if names.last() == Some(&name) {
            *values
                .last_mut()
                .expect("record value exists for duplicate name") = value;
        } else {
            names.push(name);
            values.push(value);
        }
    }
    (names.into_boxed_slice(), values)
}

pub fn runtime_shape_stats() -> RuntimeShapeStats {
    let live_shapes = {
        let shapes = runtime_record_shapes()
            .read()
            .expect("runtime record shape interner poisoned");
        shapes.preloaded.len()
            + shapes
                .dynamic
                .values()
                .filter(|shape| shape.strong_count() != 0)
                .count()
    };
    RuntimeShapeStats {
        hits: RUNTIME_SHAPE_HITS.load(Ordering::Relaxed),
        misses: RUNTIME_SHAPE_MISSES.load(Ordering::Relaxed),
        live_shapes,
    }
}

#[derive(Clone, Debug)]
pub enum RecordMap {
    Dynamic(BTreeMap<Arc<str>, Value>),
    Shaped {
        shape: Arc<RecordShapeData>,
        // `Arc` so cloning a shaped record (e.g. binding a stream item to a
        // block param and to `.`) is a refcount bump rather than copying the
        // whole value vector. `get_mut`/`insert` copy-on-write via `Arc::make_mut`.
        values: Arc<[Value]>,
    },
}

impl RecordMap {
    pub(crate) fn shared_identity(&self) -> Option<(&Arc<RecordShapeData>, &Arc<[Value]>)> {
        match self {
            Self::Shaped { shape, values } => Some((shape, values)),
            Self::Dynamic(_) => None,
        }
    }
}

impl PartialEq for RecordMap {
    fn eq(&self, other: &Self) -> bool {
        if self.len() != other.len() {
            return false;
        }
        if let (Self::Shaped { shape, values, .. }, Self::Shaped { .. }) = (self, other) {
            return shape.names.iter().zip(values.iter()).all(|(&key, value)| {
                other.get_name(key).is_some_and(|other| other == value)
            });
        }
        self.iter()
            .all(|(key, value)| other.get(key).is_some_and(|other| other == value))
    }
}

impl Eq for RecordMap {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FsEntryKind {
    Dir,
    File,
    Symlink,
    Other,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FsEntryValue {
    path: Arc<PathBuf>,
    kind: FsEntryKind,
}

impl FsEntryValue {
    pub fn new(path: PathBuf, file_type: std::fs::FileType) -> Self {
        let kind = if file_type.is_dir() {
            FsEntryKind::Dir
        } else if file_type.is_file() {
            FsEntryKind::File
        } else if file_type.is_symlink() {
            FsEntryKind::Symlink
        } else {
            FsEntryKind::Other
        };
        Self {
            path: Arc::new(path),
            kind,
        }
    }

    /// Type validation borrows native bytes without constructing a Path value.
    pub(crate) fn path_bytes(&self) -> &[u8] {
        self.path.as_os_str().as_bytes()
    }

    /// Presence does not fetch metadata or construct the field's value.
    pub fn has_field(&self, name: &str) -> bool {
        matches!(
            name,
            "accessed"
                | "blocks_512"
                | "gid"
                | "mode"
                | "modified"
                | "size"
                | "uid"
                | "path"
                | "name"
                | "name_bytes"
                | "ext"
                | "kind"
                | "executable"
                | "group_executable"
                | "other_executable"
                | "owner_executable"
                | "setgid"
                | "setuid"
                | "sticky"
                | "world_writable"
        )
    }

    pub fn field_value(&self, name: &str) -> Option<Result<Value, RuntimeError>> {
        let value = match name {
            "accessed" | "blocks_512" | "gid" | "mode" | "modified" | "size" | "uid" => {
                return Some(Err(RuntimeError::new(
                    "metadata-unavailable",
                    format!(
                        "filesystem entry field `{name}` requires stat=true; this entry was created with stat=false"
                    ),
                )));
            }
            "path" => PathValue::new(self.path.as_os_str().as_bytes().to_vec()).map(Value::Path),
            "name" => Ok(Value::Str(
                self.path
                    .file_name()
                    .map(|name| Arc::<str>::from(name.to_string_lossy().as_ref()))
                    .unwrap_or_else(|| "".into()),
            )),
            "name_bytes" => Ok(Value::Bytes(
                self.path
                    .file_name()
                    .map(|name| name.as_bytes().to_vec())
                    .unwrap_or_default(),
            )),
            "ext" => Ok(Value::Str(
                self.path
                    .extension()
                    .map(|name| Arc::<str>::from(name.to_string_lossy().as_ref()))
                    .unwrap_or_else(|| "".into()),
            )),
            "kind" => Ok(Value::Str(Arc::from(self.kind.as_str()))),
            "executable" | "group_executable" | "other_executable" | "owner_executable"
            | "setgid" | "setuid" | "sticky" | "world_writable" => {
                return Some(Err(RuntimeError::new(
                    "metadata-unavailable",
                    format!(
                        "filesystem entry field `{name}` requires stat=true; this entry was created with stat=false"
                    ),
                )));
            }
            _ => return None,
        };
        Some(value)
    }

    pub fn to_record_map(&self) -> Result<RecordMap, RuntimeError> {
        let mut fields = Vec::new();
        for name in [
            "accessed",
            "blocks_512",
            "executable",
            "ext",
            "gid",
            "group_executable",
            "kind",
            "mode",
            "modified",
            "name",
            "name_bytes",
            "other_executable",
            "owner_executable",
            "path",
            "setgid",
            "setuid",
            "size",
            "sticky",
            "uid",
            "world_writable",
        ] {
            let value = self
                .field_value(name)
                .expect("fs entry field list is complete")?;
            fields.push((Name::intern(name), value));
        }
        Ok(RecordMap::from_name_values(fields))
    }
}

impl FsEntryKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Dir => "dir",
            Self::File => "file",
            Self::Symlink => "symlink",
            Self::Other => "other",
        }
    }
}

impl Default for RecordMap {
    fn default() -> Self {
        Self::new()
    }
}

impl RecordMap {
    pub fn new() -> Self {
        Self::Dynamic(BTreeMap::new())
    }

    pub fn shaped(shape: &RecordShape, values: Vec<Value>) -> Self {
        assert_eq!(shape.data.names.len(), values.len());
        Self::Shaped {
            shape: Arc::clone(&shape.data),
            values: Arc::from(values),
        }
    }

    /// A record whose dynamic names the active symbol owner does not hold is
    /// keyed by spelling. A name that may no longer mean its producer's
    /// spelling gets a key no field name can spell.
    #[inline]
    pub fn from_name_values(fields: Vec<(Name, Value)>) -> Self {
        let (names, values) = unique_sorted_fields(fields);
        Self::shaped_or_spelled(names, values)
    }

    /// Like [`Self::from_name_values`], but returns a name that has no
    /// trustworthy spelling instead of marking it.
    pub fn try_from_name_values(fields: Vec<(Name, Value)>) -> Result<Self, Name> {
        let (names, values) = unique_sorted_fields(fields);
        match intern_record_shape(names) {
            Ok(shape) => Ok(Self::Shaped { shape, values: Arc::from(values) }),
            Err(names) => Self::spelled(&names, values),
        }
    }

    #[inline]
    fn shaped_or_spelled(names: Box<[Name]>, values: Vec<Value>) -> Self {
        match intern_record_shape(names) {
            Ok(shape) => Self::Shaped { shape, values: Arc::from(values) },
            Err(names) => Self::spelled_or_marked(&names, values),
        }
    }

    #[cold]
    #[inline(never)]
    fn spelled_or_marked(names: &[Name], values: Vec<Value>) -> Self {
        let spellings = crate::symbol::foreign_spellings(SymbolOwner::current().as_ref(), names);
        Self::Dynamic(names.iter().zip(spellings).zip(values).map(|((name, spelling), value)| {
            let key = spelling.unwrap_or_else(|| Arc::from(format!("<invalid-symbol:{}>", name.symbol().raw())));
            (key, value)
        }).collect())
    }

    fn spelled(names: &[Name], values: Vec<Value>) -> Result<Self, Name> {
        let spellings = crate::symbol::foreign_spellings(SymbolOwner::current().as_ref(), names);
        let mut fields = BTreeMap::new();
        for ((name, spelling), value) in names.iter().zip(spellings).zip(values) {
            fields.insert(spelling.ok_or(*name)?, value);
        }
        Ok(Self::Dynamic(fields))
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Self::Dynamic(fields) => fields.get(key),
            Self::Shaped { shape, values, .. } => Name::with_lookup(key, |name| shape.field_index(name))
                .flatten()
                .map(|index| &values[index]),
        }
    }

    pub fn get_name(&self, key: Name) -> Option<&Value> {
        match self {
            Self::Dynamic(fields) => {
                let key_text = key.as_str();
                fields.get::<str>(key_text.as_str())
            }
            Self::Shaped { shape, values, .. } => shape.field_index(key)
                .map(|index| &values[index]),
        }
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        match self {
            Self::Dynamic(fields) => fields.get_mut(key),
            Self::Shaped { shape, values, .. } => Name::with_lookup(key, |name| shape.field_index(name))
                .flatten()
                .map(|index| &mut Arc::make_mut(values)[index]),
        }
    }

    pub fn insert(&mut self, key: Arc<str>, value: Value) -> Option<Value> {
        if let Self::Shaped { shape, values, .. } = self
            && let Some(index) = Name::with_lookup(&key, |name| shape.field_index(name)).flatten()
        {
            return Some(std::mem::replace(&mut Arc::make_mut(values)[index], value));
        }
        self.ensure_dynamic().insert(key, value)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Dynamic(fields) => fields.len(),
            Self::Shaped { values, .. } => values.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn keys(&self) -> RecordKeys<'_> {
        match self {
            Self::Dynamic(fields) => RecordKeys::Dynamic(fields.keys()),
            Self::Shaped { shape, .. } => RecordKeys::Shaped(shape.texts.iter()),
        }
    }

    pub fn values(&self) -> RecordValues<'_> {
        match self {
            Self::Dynamic(fields) => RecordValues::Dynamic(fields.values()),
            Self::Shaped { values, .. } => RecordValues::Shaped(values.iter()),
        }
    }

    pub(crate) fn for_each_value_mut(&mut self, mut visit: impl FnMut(&mut Value)) {
        match self {
            Self::Dynamic(fields) => fields.values_mut().for_each(visit),
            Self::Shaped { values, .. } => Arc::make_mut(values).iter_mut().for_each(&mut visit),
        }
    }

    pub fn iter(&self) -> RecordIter<'_> {
        match self {
            Self::Dynamic(fields) => RecordIter::Dynamic(fields.iter()),
            Self::Shaped { shape, values, .. } => RecordIter::Shaped {
                keys: shape.texts.iter(),
                values: values.iter(),
            },
        }
    }

    pub(crate) fn owned_key_iter(&self) -> RecordOwnedKeyIter<'_> {
        match self {
            Self::Dynamic(fields) => RecordOwnedKeyIter::Dynamic(fields.iter()),
            Self::Shaped { shape, values, .. } => RecordOwnedKeyIter::Shaped {
                keys: shape.texts.iter(),
                values: values.iter(),
            },
        }
    }

    fn ensure_dynamic(&mut self) -> &mut BTreeMap<Arc<str>, Value> {
        if matches!(self, Self::Shaped { .. }) {
            let mut fields = BTreeMap::new();
            for (key, value) in self.iter() {
                fields.insert(Arc::from(key), value.clone());
            }
            *self = Self::Dynamic(fields);
        }
        let Self::Dynamic(fields) = self else {
            unreachable!("shaped record converted to dynamic")
        };
        fields
    }
}

impl<const N: usize> From<[(Arc<str>, Value); N]> for RecordMap {
    fn from(fields: [(Arc<str>, Value); N]) -> Self {
        if N <= 8 {
            // Intern in source order and sort stably so duplicate fields
            // retain the same last-wins semantics as the vector path.
            let mut fields = fields.map(|(key, value)| (Name::intern(key.as_ref()), value));
            fields.sort_by_key(|(name, _)| *name);
            let (names, values) = collect_sorted_fields(fields.into_iter());
            return Self::shaped_or_spelled(names, values);
        }
        Self::from_name_values(
            fields
                .into_iter()
                .map(|(key, value)| (Name::intern(key.as_ref()), value))
                .collect(),
        )
    }
}

impl From<BTreeMap<Arc<str>, Value>> for RecordMap {
    fn from(fields: BTreeMap<Arc<str>, Value>) -> Self {
        let mut names = Vec::with_capacity(fields.len());
        let mut values = Vec::with_capacity(fields.len());
        for (key, value) in fields {
            names.push(Name::intern(key.as_ref()));
            values.push(value);
        }
        Self::shaped_or_spelled(names.into_boxed_slice(), values)
    }
}

impl FromIterator<(Arc<str>, Value)> for RecordMap {
    fn from_iter<T: IntoIterator<Item = (Arc<str>, Value)>>(iter: T) -> Self {
        Self::from_name_values(
            iter.into_iter()
                .map(|(key, value)| (Name::intern(key.as_ref()), value))
                .collect(),
        )
    }
}

impl IntoIterator for RecordMap {
    type Item = (Arc<str>, Value);
    type IntoIter = std::vec::IntoIter<(Arc<str>, Value)>;

    fn into_iter(self) -> Self::IntoIter {
        match self {
            Self::Dynamic(fields) => fields.into_iter().collect::<Vec<_>>().into_iter(),
            Self::Shaped { shape, values, .. } => shape
                .texts
                .iter()
                .map(|key| Arc::from(key.as_str()))
                .zip(values.iter().cloned())
                .collect::<Vec<_>>()
                .into_iter(),
        }
    }
}

impl<'a> IntoIterator for &'a RecordMap {
    type Item = (&'a str, &'a Value);
    type IntoIter = RecordIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

pub enum RecordIter<'a> {
    Dynamic(std::collections::btree_map::Iter<'a, Arc<str>, Value>),
    Shaped {
        keys: std::slice::Iter<'a, NameText>,
        values: std::slice::Iter<'a, Value>,
    },
}

pub(crate) enum RecordOwnedKeyIter<'a> {
    Dynamic(std::collections::btree_map::Iter<'a, Arc<str>, Value>),
    Shaped {
        keys: std::slice::Iter<'a, NameText>,
        values: std::slice::Iter<'a, Value>,
    },
}

impl<'a> Iterator for RecordOwnedKeyIter<'a> {
    type Item = (NameText, &'a Value);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Dynamic(iter) => iter
                .next()
                .map(|(key, value)| (NameText::Dynamic(Arc::clone(key)), value)),
            Self::Shaped { keys, values } => keys.next().cloned().zip(values.next()),
        }
    }
}

impl<'a> Iterator for RecordIter<'a> {
    type Item = (&'a str, &'a Value);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Dynamic(iter) => iter.next().map(|(key, value)| (key.as_ref(), value)),
            Self::Shaped { keys, values } => keys
                .next()
                .zip(values.next())
                .map(|(key, value)| (key.as_str(), value)),
        }
    }
}

pub enum RecordKeys<'a> {
    Dynamic(std::collections::btree_map::Keys<'a, Arc<str>, Value>),
    Shaped(std::slice::Iter<'a, NameText>),
}

impl<'a> Iterator for RecordKeys<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Dynamic(iter) => iter.next().map(AsRef::as_ref),
            Self::Shaped(iter) => iter.next().map(NameText::as_str),
        }
    }
}

pub enum RecordValues<'a> {
    Dynamic(std::collections::btree_map::Values<'a, Arc<str>, Value>),
    Shaped(std::slice::Iter<'a, Value>),
}

impl<'a> Iterator for RecordValues<'a> {
    type Item = &'a Value;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Dynamic(iter) => iter.next(),
            Self::Shaped(iter) => iter.next(),
        }
    }
}

const QUALIFIED_FUNCTION_TAG: u32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct FunctionName(u32);

impl FunctionName {
    pub fn name(name: Name) -> Self {
        let raw = name.symbol().raw();
        debug_assert_eq!(raw & (1 << 31), 0);
        Self(raw << 1)
    }

    pub fn qualified(name: QualifiedName) -> Self {
        let index = qualified_function_names()
            .write()
            .expect("qualified function interner poisoned")
            .intern(name);
        Self((index << 1) | QUALIFIED_FUNCTION_TAG)
    }

    pub fn as_name(self) -> Option<Name> {
        (self.0 & QUALIFIED_FUNCTION_TAG == 0)
            .then(|| Name::from_symbol(crate::symbol::Symbol::from_raw(self.0 >> 1)))
    }

    pub fn as_qualified(self) -> Option<QualifiedName> {
        if self.0 & QUALIFIED_FUNCTION_TAG == 0 {
            return None;
        }
        qualified_function_names()
            .read()
            .expect("qualified function interner poisoned")
            .resolve(self.0 >> 1)
    }

    pub fn display_name(&self) -> String {
        if let Some(name) = self.as_name() {
            name.to_string()
        } else if let Some(name) = self.as_qualified() {
            name.to_string()
        } else {
            "<unknown-function>".to_string()
        }
    }
}

impl From<Name> for FunctionName {
    fn from(value: Name) -> Self {
        Self::name(value)
    }
}

impl From<QualifiedName> for FunctionName {
    fn from(value: QualifiedName) -> Self {
        Self::qualified(value)
    }
}

struct QualifiedFunctionNames {
    by_name: FxHashMap<QualifiedName, u32>,
    names: Vec<QualifiedName>,
}

impl QualifiedFunctionNames {
    fn intern(&mut self, name: QualifiedName) -> u32 {
        if let Some(index) = self.by_name.get(&name) {
            return *index;
        }
        let index = self.names.len() as u32;
        debug_assert_eq!(index & (1 << 31), 0);
        self.names.push(name);
        self.by_name.insert(name, index);
        index
    }

    fn resolve(&self, index: u32) -> Option<QualifiedName> {
        self.names.get(index as usize).copied()
    }
}

fn qualified_function_names() -> &'static RwLock<QualifiedFunctionNames> {
    static NAMES: OnceLock<RwLock<QualifiedFunctionNames>> = OnceLock::new();
    NAMES.get_or_init(|| {
        RwLock::new(QualifiedFunctionNames {
            by_name: FxHashMap::default(),
            names: Vec::new(),
        })
    })
}

#[derive(Clone)]
pub struct CallableValue {
    representation: CallableRepresentation,
}

#[derive(Clone)]
enum CallableRepresentation {
    Named { kind: crate::sema::types::CallableKind, identity: FunctionName, owner: Option<Arc<CallableNameOwner>> },
    Prepared {
        identity: FunctionName,
        logical_identity: FunctionName,
        instance: Arc<crate::runtime::eval::PreparedCallable>,
        _generation: Option<Arc<crate::runtime::eval::ModuleGeneration>>,
    },
}

#[derive(Clone)]
pub(in crate::runtime) struct CallableNameOwner {
    logical_identity: FunctionName,
    generation: Option<Arc<crate::runtime::eval::ModuleGeneration>>,
    declaration: Option<(u64, FunctionName)>,
}

impl CallableNameOwner {
    pub(in crate::runtime) fn dynamic(function: FunctionName, namespace: u64) -> Self { Self { logical_identity: function, generation: None, declaration: Some((namespace, function)) } }
    pub(in crate::runtime) fn declaration(&self) -> Option<(u64, FunctionName)> { self.declaration }
}

impl fmt::Debug for CallableNameOwner {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("CallableNameOwner").field("logical_identity", &self.logical_identity).finish()
    }
}

#[derive(Clone)]
pub(in crate::runtime) enum CallableBindingLease {
    External(Arc<crate::runtime::eval::BindingNamespaceLease>),
    Internal(u64),
}

impl CallableValue {
    pub fn named(kind: crate::sema::types::CallableKind, identity: FunctionName) -> Self {
        Self { representation: CallableRepresentation::Named { kind, identity, owner: None } }
    }

    pub(in crate::runtime) fn named_with_owner(kind: crate::sema::types::CallableKind, identity: FunctionName, owner: Arc<CallableNameOwner>) -> Self {
        Self { representation: CallableRepresentation::Named { kind, identity, owner: Some(owner) } }
    }

    pub(in crate::runtime) fn module_export(kind: crate::sema::types::CallableKind, identity: FunctionName, target: FunctionName, generation: Arc<crate::runtime::eval::ModuleGeneration>) -> Self {
        let declaration = Some((generation.binding_namespace(), target));
        Self { representation: CallableRepresentation::Named { kind, identity, owner: Some(Arc::new(CallableNameOwner { logical_identity: identity, generation: Some(generation), declaration })) } }
    }

    pub fn kind(&self) -> crate::sema::types::CallableKind {
        match &self.representation {
            CallableRepresentation::Named { kind, .. } => *kind,
            CallableRepresentation::Prepared { instance, .. } => instance.kind(),
        }
    }

    pub fn identity(&self) -> FunctionName { self.logical_identity() }

    pub(in crate::runtime) fn dispatch_identity(&self) -> FunctionName {
        match &self.representation {
            CallableRepresentation::Named { identity, .. }
            | CallableRepresentation::Prepared { identity, .. } => *identity,
        }
    }

    #[cfg(test)]
    pub(in crate::runtime) fn prepared(identity: FunctionName, instance: Arc<crate::runtime::eval::PreparedCallable>) -> Self {
        Self { representation: CallableRepresentation::Prepared { identity, logical_identity: identity, instance, _generation: None } }
    }

    pub(in crate::runtime) fn reprepare(&self, instance: Arc<crate::runtime::eval::PreparedCallable>) -> Self {
        self.reprepare_with_identity(self.dispatch_identity(), instance)
    }

    fn logical_identity(&self) -> FunctionName {
        match &self.representation {
            CallableRepresentation::Named { identity, owner, .. } => owner.as_ref().map_or(*identity, |owner| owner.logical_identity),
            CallableRepresentation::Prepared { logical_identity, .. } => *logical_identity,
        }
    }

    pub(in crate::runtime) fn module_generation(&self) -> Option<&Arc<crate::runtime::eval::ModuleGeneration>> {
        match &self.representation {
            CallableRepresentation::Named { owner, .. } => owner.as_ref().and_then(|owner| owner.generation.as_ref()),
            CallableRepresentation::Prepared { _generation, .. } => _generation.as_ref(),
        }
    }

    pub(in crate::runtime) fn reprepare_with_identity(&self, identity: FunctionName, mut instance: Arc<crate::runtime::eval::PreparedCallable>) -> Self {
        let generation = self.module_generation().cloned();
        if let Some(lease) = self.binding_lease_state() { Arc::make_mut(&mut instance).binding_lease = Some(lease.clone()); }
        if let Some(declaration) = self.declaration() { Arc::make_mut(&mut instance).declaration = Some(declaration); }
        Self { representation: CallableRepresentation::Prepared { identity, logical_identity: self.logical_identity(), instance, _generation: generation } }
    }

    fn declaration(&self) -> Option<(u64, FunctionName)> {
        match &self.representation {
            CallableRepresentation::Named { owner, .. } => owner.as_ref().and_then(|owner| owner.declaration),
            CallableRepresentation::Prepared { instance, .. } => instance.declaration,
        }
    }

    pub(in crate::runtime) fn binding_lease(&self) -> Option<&Arc<crate::runtime::eval::BindingNamespaceLease>> {
        match self.binding_lease_state() { Some(CallableBindingLease::External(lease)) => Some(lease), _ => None }
    }

    fn binding_lease_state(&self) -> Option<&CallableBindingLease> {
        self.instance().and_then(|instance| instance.binding_lease.as_ref())
    }

    pub(in crate::runtime) fn has_binding_lease_state(&self) -> bool { self.binding_lease_state().is_some() }

    pub(in crate::runtime) fn internal_binding_namespace(&self) -> Option<u64> {
        match self.binding_lease_state() { Some(CallableBindingLease::Internal(namespace)) => Some(*namespace), _ => None }
    }

    pub(in crate::runtime) fn retain_binding_lease(&mut self, lease: Arc<crate::runtime::eval::BindingNamespaceLease>) {
        if let CallableRepresentation::Prepared { instance, .. } = &mut self.representation {
            Arc::make_mut(instance).binding_lease = Some(CallableBindingLease::External(lease));
        }
    }

    pub(in crate::runtime) fn retain_declaration(&mut self, declaration: (u64, FunctionName)) {
        if let CallableRepresentation::Prepared { instance, .. } = &mut self.representation {
            Arc::make_mut(instance).declaration.get_or_insert(declaration);
        }
    }

    pub(in crate::runtime) fn internalize_binding_lease(&mut self) -> Option<u64> {
        let CallableRepresentation::Prepared { instance, .. } = &mut self.representation else { return None; };
        let Some(lease) = &mut Arc::make_mut(instance).binding_lease else { return None; };
        let namespace = match lease { CallableBindingLease::External(lease) => lease.namespace(), CallableBindingLease::Internal(namespace) => *namespace };
        *lease = CallableBindingLease::Internal(namespace);
        Some(namespace)
    }

    pub(in crate::runtime) fn retain_module_generation(&mut self, generation: Arc<crate::runtime::eval::ModuleGeneration>, identity: Option<FunctionName>) {
        if let CallableRepresentation::Prepared { _generation, logical_identity, instance, identity: dispatch, .. } = &mut self.representation {
            Arc::make_mut(instance).declaration = Some((generation.binding_namespace(), *dispatch));
            *_generation = Some(generation);
            if let Some(identity) = identity { *logical_identity = identity; }
        }
    }

    pub(in crate::runtime) fn instance(&self) -> Option<&Arc<crate::runtime::eval::PreparedCallable>> {
        match &self.representation { CallableRepresentation::Named { .. } => None, CallableRepresentation::Prepared { instance, .. } => Some(instance) }
    }
}

impl fmt::Debug for CallableValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("CallableValue").field(&self.kind()).field(&self.identity()).finish()
    }
}

impl PartialEq for CallableValue {
    fn eq(&self, other: &Self) -> bool {
        self.kind() == other.kind() && match (self.declaration(), other.declaration()) {
            (Some(left), Some(right)) => left == right,
            (None, None) => self.logical_identity() == other.logical_identity(),
            _ => false,
        }
    }
}

impl Eq for CallableValue {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(FloatValue),
    Duration(DurationValue),
    Str(Arc<str>),
    Bytes(Vec<u8>),
    Digest(Box<DigestValue>),
    FsTree(FsTreeValue),
    Regex(RegexValue),
    Path(PathValue),
    List(Vec<Value>),
    Map(BTreeMap<MapKey, Value>),
    /// Distinct elements in key order.
    Set(BTreeSet<MapKey>),
    Stream(Box<StreamValue>),
    Record(RecordMap),
    FsEntry(FsEntryValue),
    Module(RecordMap),
    Result(ResultValue),
    Status(ProcessStatus),
    EnvPathList(EnvPathListSnapshot),
    // Boxed: `RuntimeError` is large (~9 fields); inlining it made every `Value`
    // ~216 bytes, so every move/clone `memmove`d that much. Boxing keeps `Value`
    // small (errors are the cold path).
    Error(Box<RuntimeError>),
    RunError(Box<RunError>),
    Callable(CallableValue),
    Command(Box<CommandPlan>),
    ProcessHandle(Box<ProcessHandleValue>),
    NetJob(Box<NetJobValue>),
    FsRoot(FsRootValue),
    FsFile(FsFileValue),
    SharedMap(SharedMapValue),
    FsLock(Box<FsLockValue>),
    SshSession(SshSessionValue),
    SqliteDb(SqliteDbValue),
    NetSocket(Box<NetSocketValue>),
    Unit,
    Tag {
        type_name: Name,
        name: Arc<str>,
        fields: Vec<Value>,
        wire: Option<Arc<crate::sema::wire_enums::WireEnumMapping>>,
    },
}

impl Value {
    pub fn digest(digest: DigestValue) -> Self {
        Self::Digest(Box::new(digest))
    }

    pub fn stream(stream: StreamValue) -> Self {
        Self::Stream(Box::new(stream))
    }

    pub fn ok(value: Value) -> Self {
        Self::Result(ResultValue::Ok(Box::new(value)))
    }

    pub fn err(error: Value) -> Self {
        Self::Result(ResultValue::Err(Box::new(error)))
    }

    pub fn type_name(&self) -> &'static str {
        crate::runtime::eval::runtime_value_type_name(self)
    }

    pub fn error_kind(&self) -> Option<&str> {
        match self {
            Self::Error(error) => Some(&error.kind),
            Self::RunError(error) => Some(&error.kind),
            _ => None,
        }
    }

    pub fn error_message(&self) -> Option<&str> {
        match self {
            Self::Error(error) => Some(&error.message),
            Self::RunError(error) => Some(&error.message),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnvPathListSnapshot {
    entries: Arc<[PathValue]>,
}

impl EnvPathListSnapshot {
    pub(crate) fn from_environment(entries: Vec<PathValue>) -> Self {
        Self { entries: entries.into() }
    }

    pub(crate) fn entries(&self) -> &[PathValue] { &self.entries }
}

#[derive(Clone, Copy, Debug)]
pub struct FloatValue(pub f64);

impl PartialEq for FloatValue {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for FloatValue {}

impl FloatValue {
    pub fn new(value: f64) -> Self {
        Self(value)
    }

    pub fn format(self) -> String {
        if self.0.is_nan() {
            "NaN".to_string()
        } else if self.0 == f64::INFINITY {
            "Infinity".to_string()
        } else if self.0 == f64::NEG_INFINITY {
            "-Infinity".to_string()
        } else {
            self.0.to_string()
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DigestValue {
    pub algorithm: String,
    pub bytes: Vec<u8>,
}

pub use crate::modules::fs::FsTreeValue;

#[derive(Clone, Debug)]
pub struct RegexValue {
    pub pattern: String,
    pub regex: Arc<regex_lite::Regex>,
}

impl PartialEq for RegexValue {
    fn eq(&self, other: &Self) -> bool {
        self.pattern == other.pattern
    }
}

impl Eq for RegexValue {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DurationValue {
    pub millis: u64,
}

impl DurationValue {
    pub fn from_literal(literal: &str) -> Option<Self> {
        let (number, multiplier) = if let Some(number) = literal.strip_suffix("ms") {
            (number, 1)
        } else if let Some(number) = literal.strip_suffix('s') {
            (number, 1_000)
        } else if let Some(number) = literal.strip_suffix('m') {
            (number, 60_000)
        } else {
            let number = literal.strip_suffix('h')?;
            (number, 3_600_000)
        };
        let amount = number.parse::<u64>().ok()?;
        Some(Self {
            millis: amount.checked_mul(multiplier)?,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandPlan {
    /// The program to execute, by name or path.
    pub target: Vec<u8>,
    /// The child's `argv[0]`, which need not name `target`.
    pub argv0: Vec<u8>,
    /// The child's arguments after `argv[0]`.
    pub argv: Vec<Vec<u8>>,
    pub cwd: Option<PathValue>,
    /// Overrides by name. A value is the bytes the child receives: text as
    /// UTF-8 and a Path as its native bytes, never its display text.
    pub env: BTreeMap<String, Vec<u8>>,
    /// Use only the plan's environment, rather than overlaying an inherited snapshot.
    pub env_clear: bool,
    pub redirections: Vec<CommandRedirection>,
    pub timeout: Option<DurationValue>,
    pub cpu_max: Option<i64>,
    pub accepted_exit_codes: Option<AcceptedExitCodes>,
    pub detach: bool,
    pub new_session: bool,
    pub ignore_hup: bool,
    /// Keep the child in the caller's process group rather than its own.
    /// Contradicts `detach` and `new_session`, which create a group or session.
    pub same_group: bool,
    pub rooted_executable: Option<crate::runtime::process::RootedExecutable>,
    pub cgroup: Option<PathValue>,
    pub credentials: Option<crate::runtime::credentials::Credentials>,
    pub confinement: Option<ConfinementPlan>,
}

/// The Landlock domain a planned child enters, with paths as the script wrote them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfinementPlan {
    pub read: Vec<PathValue>,
    pub write: Vec<PathValue>,
    pub tcp: crate::runtime::confinement::TcpAccess,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CommandRedirection {
    Input {
        bytes: Arc<[u8]>,
    },
    File {
        stream: CommandRedirectionStream,
        mode: CommandRedirectionMode,
        path: PathValue,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommandRedirectionStream {
    Stdin,
    Stdout,
    Stderr,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommandRedirectionMode {
    Read,
    Write,
    Append,
}

#[derive(Clone, Debug)]
pub struct ProcessHandleValue {
    pub id: u64,
    pub(crate) owner: Arc<()>,
    pub pid: i64,
    pub group_id: Option<i64>,
    pub command: Arc<str>,
    pub argv: Arc<[Arc<str>]>,
    pub detached: bool,
}

impl PartialEq for ProcessHandleValue {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.owner, &other.owner)
    }
}
impl Eq for ProcessHandleValue {}

/// Opaque filesystem capability identity. Aliases share explicit close state;
/// child roots retain their own open directory handle. The owner token prevents
/// a capability passed between evaluators from selecting an unrelated slot.
#[derive(Clone, Debug)]
pub struct FsRootValue {
    pub(crate) id: i64,
    pub(crate) owner: Arc<()>,
}

impl PartialEq for FsRootValue {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.owner, &other.owner)
    }
}
impl Eq for FsRootValue {}

/// Opaque open-file capability identity. Aliases share explicit close state;
/// the owner token prevents a capability passed between evaluators from
/// selecting an unrelated slot.
#[derive(Clone, Debug)]
pub struct FsFileValue {
    pub(crate) id: i64,
    pub(crate) owner: Arc<()>,
}

impl PartialEq for FsFileValue {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.owner, &other.owner)
    }
}
impl Eq for FsFileValue {}

/// Opaque shared-mapping capability identity, with the same aliasing and
/// owner-token rules as FsFile.
#[derive(Clone, Debug)]
pub struct SharedMapValue {
    pub(crate) id: i64,
    pub(crate) owner: Arc<()>,
}

impl PartialEq for SharedMapValue {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.owner, &other.owner)
    }
}
impl Eq for SharedMapValue {}

#[derive(Clone, Debug)]
pub struct SqliteDbValue {
    pub(crate) id: i64,
    pub(crate) owner: Arc<()>,
}

impl PartialEq for SqliteDbValue {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.owner, &other.owner)
    }
}
impl Eq for SqliteDbValue {}

/// A live network connection of this evaluator. The fields of its endpoint were
/// read when it was opened, so they stay readable after it is closed.
#[derive(Clone, Debug)]
pub struct NetSocketValue {
    pub(crate) id: i64,
    pub(crate) owner: Arc<()>,
    pub(crate) endpoint: NetEndpoint,
}

#[derive(Clone, Debug)]
pub enum NetEndpoint {
    TcpListener { local: std::net::SocketAddr, listener: std::sync::Weak<crate::modules::net_socket::SharedListener> },
    TcpConnection { local: std::net::SocketAddr, peer: std::net::SocketAddr },
    Http2Connection { local: std::net::SocketAddr, peer: std::net::SocketAddr },
    UdpSocket { local: std::net::SocketAddr },
    HttpStream { head: Arc<RecordMap> },
}

impl NetEndpoint {
    pub(crate) fn type_name(&self) -> &'static str {
        match self {
            Self::TcpListener { .. } => "TcpListener",
            Self::TcpConnection { .. } => "TcpConnection",
            Self::UdpSocket { .. } => "UdpSocket",
            Self::HttpStream { .. } => "HttpStream",
            Self::Http2Connection { .. } => "Http2Connection",
        }
    }

    pub(crate) fn value_type(&self) -> crate::sema::types::Type {
        match self {
            Self::TcpListener { .. } => crate::sema::types::Type::TcpListener,
            Self::TcpConnection { .. } => crate::sema::types::Type::TcpConnection,
            Self::UdpSocket { .. } => crate::sema::types::Type::UdpSocket,
            Self::HttpStream { .. } => crate::sema::types::Type::HttpStream,
            Self::Http2Connection { .. } => crate::sema::types::Type::Http2Connection,
        }
    }
}

impl PartialEq for NetSocketValue {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.owner, &other.owner)
    }
}
impl Eq for NetSocketValue {}

/// Lock identity is evaluator-local. Metadata can be read without exposing
/// the live table index or allowing records to forge a release capability.
#[derive(Clone, Debug)]
pub struct FsLockValue {
    pub(crate) id: i64,
    pub(crate) owner: Arc<()>,
    pub(crate) path: PathValue,
    pub(crate) shared: bool,
}

impl PartialEq for FsLockValue {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.owner, &other.owner)
    }
}
impl Eq for FsLockValue {}

/// An opaque handle to a live SSH connection in the process-wide session table.
///
/// The handle has no textual form: it cannot be printed, serialised, traced or built from
/// any other value, so only the evaluator that received it from `ssh.connect` or a value
/// derived from it can use the session.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SshSessionValue {
    pub(crate) id: u64,
}

impl std::fmt::Debug for SshSessionValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SshSession")
    }
}

/// Opaque evaluator-owned network job identity.
///
/// The evaluator's live-job registry owns the transport task, completion
/// receiver, request metadata, and capacity reservation. Cloning the language
/// value only creates another alias to this ID.
#[derive(Clone, Debug)]
pub struct NetJobValue {
    pub id: u64,
    pub(crate) owner: Arc<()>,
}

impl PartialEq for NetJobValue {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.owner, &other.owner)
    }
}
impl Eq for NetJobValue {}

#[derive(Clone, Debug)]
pub struct StreamValue {
    pub(in crate::runtime) contract: Option<Arc<crate::runtime::eval::PreparedStreamContract>>,
    pub items: Vec<StreamItem>,
    pub(crate) source: Option<StreamSource>,
    /// A producer whose body is suspended until an item is pulled.
    ///
    /// Unlike `source`, whose pulls are plain host reads, this one resumes
    /// script work: it needs the evaluator that is consuming the stream, so the
    /// runtime pulls it through [`ScriptStream::pull`] rather than through
    /// `LiveStream::next`, and a pull from anywhere that has no evaluator
    /// reports that instead of quietly reporting an empty stream.
    pub(crate) script: Option<ScriptStreamState>,
    pub(crate) owner: Option<StreamOwner>,
}

/// Identity of the evaluator that owns a stream and the live resource row it
/// registered. Clones retain this identity so they cannot be adopted elsewhere.
#[derive(Clone, Debug)]
pub(crate) struct StreamOwner {
    pub(crate) id: u64,
    pub(crate) evaluator: Arc<()>,
}

impl PartialEq for StreamOwner {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && Arc::ptr_eq(&self.evaluator, &other.evaluator)
    }
}

impl Eq for StreamOwner {}

/// A pull either emits a value, ends, or asks the evaluator to pull a child.
/// Child pulls are scheduled iteratively so delegation depth does not consume
/// the native call stack.
pub(crate) enum ScriptStreamStep {
    Yielded(Value),
    Finished,
    Delegate {
        child: ScriptStreamState,
        span: Span,
        scopes: Vec<u64>,
        context: Option<crate::runtime::eval::ScopedProducerContext>,
    },
}

/// A script producer as a stream value sees it.
pub(crate) trait ScriptStream: Send {
    /// Whether the producer has already finished or been stopped.
    fn finished(&self) -> bool;

    /// Resumes the producer until it yields, finishes, or fails.
    fn poll(
        &mut self,
        evaluator: &mut crate::runtime::eval::Evaluator,
        span: Span,
    ) -> Result<ScriptStreamStep, RuntimeError>;

    /// Validate one reached item before it crosses this producer's boundary.
    fn validate_item(&self, value: &Value, span: Span) -> Result<(), RuntimeError>;

    /// Exposes values retained by a suspended producer without cloning them.
    fn visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    );

    /// Resume this frame after its delegated child has exhausted.
    fn delegated_finished(&mut self);

    /// Stores the private context after the driver detaches a delegated parent.
    fn replace_delegated_context(&mut self, _context: crate::runtime::eval::ScopedProducerContext) {
        unreachable!("only a scoped script producer supplies a delegated context");
    }

    /// Removes an active child before cancellation, retaining parent scopes
    /// while the driver stops the child first.
    fn take_delegated(
        &mut self,
    ) -> (
        Option<ScriptStreamState>,
        Vec<u64>,
        Option<crate::runtime::eval::ScopedProducerContext>,
    );

    /// Stops a producer early, running the defers its body registered.
    fn cancel(
        &mut self,
        evaluator: &mut crate::runtime::eval::Evaluator,
        span: Span,
    ) -> Result<(), RuntimeError>;
}

/// The shared, resumable state of one script producer.
#[derive(Clone)]
pub(crate) struct ScriptStreamState {
    producer: Arc<Mutex<Box<dyn ScriptStream>>>,
}

pub(crate) enum RetainedVisit {
    Visited,
    Busy,
}

impl ScriptStreamState {
    pub(crate) fn new(producer: impl ScriptStream + 'static) -> Self {
        Self {
            producer: Arc::new(Mutex::new(Box::new(producer))),
        }
    }

    pub(crate) fn lock(
        &self,
        span: Span,
    ) -> Result<std::sync::MutexGuard<'_, Box<dyn ScriptStream>>, RuntimeError> {
        self.producer.lock().map_err(|_| {
            RuntimeError::new("stream-state", "stream producer state is poisoned").with_span(span)
        })
    }

    /// Reads a suspended producer only when no pull or cancellation owns it.
    pub(crate) fn try_visit_retained_values(
        &self,
        visitor: &mut dyn for<'a> FnMut(crate::runtime::eval::RetainedValueRef<'a>),
    ) -> Result<RetainedVisit, RuntimeError> {
        match self.producer.try_lock() {
            Ok(producer) => {
                producer.visit_retained_values(visitor);
                Ok(RetainedVisit::Visited)
            }
            Err(std::sync::TryLockError::WouldBlock) => Ok(RetainedVisit::Busy),
            Err(std::sync::TryLockError::Poisoned(_)) => Err(RuntimeError::new(
                "stream-state",
                "stream producer state is poisoned",
            )),
        }
    }

    pub(crate) fn identity(&self) -> usize {
        Arc::as_ptr(&self.producer) as usize
    }

    pub(crate) fn same_as(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.producer, &other.producer)
    }
}

impl fmt::Debug for ScriptStreamState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScriptStreamState").finish_non_exhaustive()
    }
}

impl PartialEq for ScriptStreamState {
    fn eq(&self, other: &Self) -> bool {
        self.same_as(other)
    }
}

impl Eq for ScriptStreamState {}

impl PartialEq for StreamValue {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items && self.source == other.source
            && self.script == other.script && self.owner == other.owner
    }
}

impl Eq for StreamValue {}

impl StreamValue {
    pub fn from_items(items: Vec<StreamItem>) -> Self {
        Self {
            contract: None,
            items,
            source: None,
            script: None,
            owner: None,
        }
    }

    pub fn from_values(values: Vec<Value>) -> Self {
        Self {
            contract: None,
            items: values
                .into_iter()
                .enumerate()
                .map(|(index, value)| StreamItem {
                    value,
                    index,
                    source_span: None,
                })
                .collect(),
            source: None,
            script: None,
            owner: None,
        }
    }

    /// A stream whose items come from a suspended script producer.
    pub(crate) fn from_script(producer: ScriptStreamState) -> Self {
        Self {
            contract: None,
            items: Vec::new(),
            source: None,
            script: Some(producer),
            owner: None,
        }
    }

    /// Whether this stream is a script producer that has not been exhausted.
    pub(crate) fn script(&self) -> Option<&ScriptStreamState> {
        self.script.as_ref()
    }

    pub(crate) fn owner(&self) -> Option<&StreamOwner> {
        self.owner.as_ref()
    }

    pub(crate) fn from_values_live(name: &'static str, values: Vec<Value>) -> Self {
        Self::from_live(
            name,
            ValuesStream {
                values: values.into_iter(),
            },
        )
    }

    pub(crate) fn from_int_range_live(start: i64, end: i64) -> Self {
        Self::from_live("range", IntRangeStream::new(start, end))
    }

    pub(crate) fn from_queue(values: Vec<Value>) -> Self {
        Self::from_live(
            QUEUE_STREAM,
            QueueStream {
                items: values.into(),
                ended: false,
            },
        )
    }

    pub(crate) fn is_queue(&self) -> bool {
        self.source.as_ref().is_some_and(|source| source.name == QUEUE_STREAM)
    }

    pub(crate) fn queue_take(&self, span: Span) -> Result<Option<Value>, RuntimeError> {
        match &self.source {
            Some(source) => Ok(source.with_queue(span, |queue| queue.items.pop_front())?.flatten()),
            None => Ok(None),
        }
    }

    pub(crate) fn queue_push(&self, item: Value, span: Span) -> Result<(), RuntimeError> {
        let pushed = match &self.source {
            Some(source) => source.with_queue(span, |queue| {
                if queue.ended {
                    return false;
                }
                queue.items.push_back(item);
                true
            })?,
            None => None,
        };
        match pushed {
            Some(true) => Ok(()),
            Some(false) => Err(RuntimeError::new(
                "stream-push",
                "the queue was already drained to its end",
            )
            .with_span(span)),
            None => Err(RuntimeError::new(
                "stream-push",
                "only a queue from `List.to_queue()` accepts pushed items",
            )
            .with_span(span)),
        }
    }

    pub(crate) fn from_live(name: &'static str, source: impl LiveStream + 'static) -> Self {
        Self {
            contract: None,
            items: Vec::new(),
            source: Some(StreamSource::new(name, source)),
            script: None,
            owner: None,
        }
    }

    pub(crate) fn scan_lines_matching(
        &self,
        span: Span,
        budget: usize,
        matcher: &mut dyn FnMut(&str) -> bool,
    ) -> Option<Result<LineScanStep, RuntimeError>> {
        if !self.items.is_empty() || self.script.is_some() {
            return None;
        }
        let source = self.source.as_ref()?;
        source
            .scan_lines_matching(span, budget, matcher)
            .map(|result| result.map_err(pull_failure))
    }

    pub(crate) fn next_live(&self, span: Span) -> Result<Option<Value>, RuntimeError> {
        match &self.source {
            // A host source failing mid-iteration (an unreadable directory
            // under `fs.walk`, a read error under `lines()`) is an ordinary
            // error at the pulling site, catchable like the opening call's.
            Some(source) => source.next(span).map_err(pull_failure),
            None => Ok(None),
        }
    }
}

/// The failure of an iteration source, which leaves its pulling site as `?` would.
pub(crate) fn pull_failure(mut error: RuntimeError) -> RuntimeError {
    if error.abort.is_none() {
        error.propagated = true;
    }
    error.pulled()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StreamItem {
    pub value: Value,
    pub index: usize,
    pub source_span: Option<Span>,
}

pub(crate) enum LineScanStep {
    Matched(Arc<str>),
    More,
    Eof,
}

pub(crate) trait LiveStream: Send + Any {
    fn next(&mut self, span: Span) -> Result<Option<Value>, RuntimeError>;

    fn scan_lines_matching(
        &mut self,
        _span: Span,
        _budget: usize,
        _matcher: &mut dyn FnMut(&str) -> bool,
    ) -> Option<Result<LineScanStep, RuntimeError>> {
        None
    }
}

struct ValuesStream {
    values: std::vec::IntoIter<Value>,
}

impl LiveStream for ValuesStream {
    fn next(&mut self, _span: Span) -> Result<Option<Value>, RuntimeError> {
        Ok(self.values.next())
    }
}

const QUEUE_STREAM: &str = "queue";

struct QueueStream {
    items: std::collections::VecDeque<Value>,
    ended: bool,
}

impl LiveStream for QueueStream {
    fn next(&mut self, _span: Span) -> Result<Option<Value>, RuntimeError> {
        let item = self.items.pop_front();
        self.ended |= item.is_none();
        Ok(item)
    }
}

struct IntRangeStream {
    next: i64,
    remaining: u64,
    descending: bool,
}

impl IntRangeStream {
    fn new(start: i64, end: i64) -> Self {
        Self {
            next: start,
            remaining: start.abs_diff(end),
            descending: start > end,
        }
    }
}

impl LiveStream for IntRangeStream {
    fn next(&mut self, _span: Span) -> Result<Option<Value>, RuntimeError> {
        if self.remaining == 0 {
            return Ok(None);
        }
        let item = self.next;
        self.remaining -= 1;
        self.next = if self.descending {
            self.next.wrapping_sub(1)
        } else {
            self.next.wrapping_add(1)
        };
        Ok(Some(Value::Int(item)))
    }
}

#[derive(Clone)]
pub(crate) struct StreamSource {
    name: &'static str,
    state: Arc<Mutex<Option<Box<dyn LiveStream>>>>,
}

impl StreamSource {
    fn new(name: &'static str, source: impl LiveStream + 'static) -> Self {
        Self {
            name,
            state: Arc::new(Mutex::new(Some(Box::new(source)))),
        }
    }

    fn scan_lines_matching(
        &self,
        span: Span,
        budget: usize,
        matcher: &mut dyn FnMut(&str) -> bool,
    ) -> Option<Result<LineScanStep, RuntimeError>> {
        let mut source = match self.state.lock() {
            Ok(source) => source,
            Err(_) => {
                return Some(Err(RuntimeError::new(
                    "stream-state",
                    format!("{} stream state is poisoned", self.name),
                )
                .with_span(span)));
            }
        };
        let Some(live) = source.as_mut() else {
            return Some(Err(RuntimeError::new(
                "stream-canceled",
                format!("{} stream was canceled", self.name),
            )
            .with_span(span)));
        };
        live.scan_lines_matching(span, budget, matcher)
    }

    fn next(&self, span: Span) -> Result<Option<Value>, RuntimeError> {
        let mut source = self.state.lock().map_err(|_| {
            RuntimeError::new(
                "stream-state",
                format!("{} stream state is poisoned", self.name),
            )
            .with_span(span)
        })?;
        source.as_mut().ok_or_else(|| {
            RuntimeError::new("stream-canceled", format!("{} stream was canceled", self.name))
                .with_span(span)
        })?.next(span)
    }

    fn with_queue<R>(
        &self,
        span: Span,
        action: impl FnOnce(&mut QueueStream) -> R,
    ) -> Result<Option<R>, RuntimeError> {
        let mut source = self.state.lock().map_err(|_| {
            RuntimeError::new(
                "stream-state",
                format!("{} stream state is poisoned", self.name),
            )
            .with_span(span)
        })?;
        let Some(source) = source.as_mut() else {
            if self.name == QUEUE_STREAM {
                return Err(RuntimeError::new("stream-canceled", "queue stream was canceled")
                    .with_span(span));
            }
            return Ok(None);
        };
        let source: &mut dyn Any = &mut **source;
        Ok(source.downcast_mut::<QueueStream>().map(action))
    }

    pub(crate) fn cancel(&self, span: Span) -> Result<(), RuntimeError> {
        let source = self.state.lock().map_err(|_| {
            RuntimeError::new(
                "stream-state",
                format!("{} stream state is poisoned", self.name),
            )
            .with_span(span)
        })?.take();
        drop(source);
        Ok(())
    }
}

impl fmt::Debug for StreamSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StreamSource")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl PartialEq for StreamSource {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && Arc::ptr_eq(&self.state, &other.state)
    }
}

impl Eq for StreamSource {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ResultValue {
    Ok(Box<Value>),
    Err(Box<Value>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PathValue {
    pub bytes: Vec<u8>,
}

impl PathValue {
    pub fn new(bytes: impl Into<Vec<u8>>) -> Result<Self, RuntimeError> {
        let bytes = bytes.into();
        if bytes.contains(&0) {
            return Err(RuntimeError::new(
                "nul-path",
                "paths cannot contain NUL bytes",
            ));
        }
        Ok(Self { bytes })
    }

    pub fn from_text(text: impl AsRef<str>) -> Result<Self, RuntimeError> {
        Self::new(text.as_ref().as_bytes().to_vec())
    }

    pub fn join_text(&self, rhs: &str) -> Result<Self, RuntimeError> {
        self.join_bytes(rhs.as_bytes())
    }

    pub fn join_path(&self, rhs: &Self) -> Result<Self, RuntimeError> {
        self.join_bytes(&rhs.bytes)
    }

    fn join_bytes(&self, rhs: &[u8]) -> Result<Self, RuntimeError> {
        if rhs.starts_with(b"/") {
            return Self::new(rhs.to_vec());
        }

        let mut bytes = self.bytes.clone();
        if !bytes.is_empty() && !bytes.ends_with(b"/") {
            bytes.push(b'/');
        }
        bytes.extend_from_slice(rhs);
        Self::new(bytes)
    }

    pub fn display(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

#[derive(Clone)]
pub struct RuntimeError(Box<RuntimeErrorData>);

#[derive(Clone)]
pub struct RuntimeErrorData {
    pub family: String,
    pub variant: String,
    pub kind: String,
    pub message: String,
    pub payload: RecordMap,
    pub facets: Vec<String>,
    pub span: Option<Span>,
    pub contexts: Vec<ErrorContext>,
    pub cause: Option<ErrorCause>,
    pub abort: Option<AbortSignal>,
    // The `within` scope whose deadline raised this error. Only that scope
    // stops it: `try` does not capture it and no other scope reports it.
    pub(crate) within: Option<u64>,
    // Checked propagation may cross runtime-error transport before local capture.
    pub(crate) propagated: bool,
    // Retain process payloads that the diagnostic error representation cannot hold.
    pub(crate) propagated_run_error: Option<Box<RunError>>,
    pub(crate) enclosing_result: bool,
    pub(crate) root_refresh_fault: bool,
    pub(crate) family_name: Name,
    pub(crate) family_identity: Name,
    pub(crate) variant_name: Name,
    pub(crate) _symbols: SymbolOwner,
    // Carries the innermost stream-item attribution across evaluator
    // boundaries without changing the public error's debug or equality view.
    pub(crate) stream_item_attribution: Option<StreamItemErrorAttribution>,
}

impl std::ops::Deref for RuntimeError {
    type Target = RuntimeErrorData;

    fn deref(&self) -> &Self::Target { &self.0 }
}

impl std::ops::DerefMut for RuntimeError {
    fn deref_mut(&mut self) -> &mut Self::Target { &mut self.0 }
}

impl RuntimeError {
    pub fn from_data(data: RuntimeErrorData) -> Self { Self(Box::new(data)) }
    pub fn into_data(self) -> RuntimeErrorData { *self.0 }

    pub(crate) fn pulled(mut self) -> Self {
        if self.abort.is_none() && self.propagated {
            self.enclosing_result = true;
        }
        self
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct StreamItemErrorAttribution {
    pub(crate) stage: &'static str,
    pub(crate) item_index: usize,
    pub(crate) trace_error: crate::trace::TraceError,
    pub(crate) trace_emitted: bool,
}

impl fmt::Debug for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RuntimeError")
            .field("family", &self.family)
            .field("variant", &self.variant)
            .field("kind", &self.kind)
            .field("message", &self.message)
            .field("payload", &self.payload)
            .field("facets", &self.facets)
            .field("span", &self.span)
            .field("contexts", &self.contexts)
            .field("cause", &self.cause)
            .field("abort", &self.abort)
            .field("within", &self.within)
            .field("propagated", &self.propagated)
            .field("propagated_run_error", &self.propagated_run_error)
            .field("enclosing_result", &self.enclosing_result)
            .field("family_name", &self.family_name)
            .field("family_identity", &self.family_identity)
            .field("variant_name", &self.variant_name)
            .field("_symbols", &self._symbols)
            .finish()
    }
}

impl PartialEq for RuntimeError {
    fn eq(&self, other: &Self) -> bool { self.eq_with_payload(other, |left, right| left == right) }
}

impl RuntimeError {
    pub(crate) fn eq_with_payload(&self, other: &Self, payload_eq: impl Fn(&RecordMap, &RecordMap) -> bool) -> bool {
        self.family == other.family
            && self.variant == other.variant
            && self.kind == other.kind
            && self.message == other.message
            && payload_eq(&self.payload, &other.payload)
            && self.facets == other.facets
            && self.span == other.span
            && self.contexts == other.contexts
            && self.cause == other.cause
            && self.abort == other.abort
            && self.within == other.within
            && self.propagated == other.propagated
            && self.propagated_run_error == other.propagated_run_error
            && self.enclosing_result == other.enclosing_result
            && self.family_name == other.family_name
            && self.family_identity == other.family_identity
            && self.variant_name == other.variant_name
            && self._symbols == other._symbols
    }
}

impl Eq for RuntimeError {}

#[cfg(test)]
mod runtime_error_attribution_tests {
    use super::{RuntimeError, StreamItemErrorAttribution};
    use crate::trace::TraceError;

    #[test]
    fn runtime_error_size() {
        assert!(std::mem::size_of::<RuntimeError>() <= 16);
    }

    #[test]
    fn stream_item_attribution_does_not_change_debug_or_equality() {
        let original = RuntimeError::new("test-error", "failed");
        let mut attributed = original.clone();
        attributed.stream_item_attribution = Some(StreamItemErrorAttribution {
            stage: "map",
            item_index: 3,
            trace_error: TraceError::new("test-error", "failed"),
            trace_emitted: true,
        });

        assert_eq!(original, attributed);
        assert_eq!(format!("{original:?}"), format!("{attributed:?}"));
    }
}

impl RuntimeError {
    pub fn new(kind: impl Into<String>, message: impl Into<String>) -> Self {
        let kind = kind.into();
        let symbols = SymbolOwner::current().unwrap_or_default();
        let variant_name = symbols.intern(&kind);
        Self::from_data(RuntimeErrorData {
            family: "Error".to_string(),
            variant: kind.clone(),
            kind,
            message: message.into(),
            payload: RecordMap::new(),
            facets: Vec::new(),
            span: None,
            contexts: Vec::new(),
            cause: None,
            abort: None,
            within: None,
            propagated: false,
            propagated_run_error: None,
            enclosing_result: false,
            root_refresh_fault: false,
            family_name: Name::ERROR,
            family_identity: Name::ERROR,
            variant_name,
            _symbols: symbols,
            stream_item_attribution: None,
        })
    }

    pub fn structured(
        family: impl Into<String>,
        variant: impl Into<String>,
        payload: RecordMap,
        facets: Vec<String>,
        message: impl Into<String>,
    ) -> Self {
        let family = family.into();
        Self::structured_with_identity(family.clone(), family, variant, payload, facets, message)
    }

    pub(crate) fn structured_with_identity(
        family: impl Into<String>,
        family_identity: impl Into<String>,
        variant: impl Into<String>,
        payload: RecordMap,
        facets: Vec<String>,
        message: impl Into<String>,
    ) -> Self {
        let family = family.into();
        let family_identity = family_identity.into();
        let variant = variant.into();
        let symbols = SymbolOwner::current().unwrap_or_default();
        let family_name = symbols.intern(&family);
        let family_identity = symbols.intern(&family_identity);
        let variant_name = symbols.intern(&variant);
        let kind = payload
            .get("kind")
            .and_then(|value| match value {
                Value::Str(kind) => Some(kind.to_string()),
                _ => None,
            })
            .unwrap_or_else(|| format!("{family}.{variant}"));
        Self::from_data(RuntimeErrorData {
            kind,
            family,
            variant,
            message: message.into(),
            payload,
            facets,
            span: None,
            contexts: Vec::new(),
            cause: None,
            abort: None,
            within: None,
            propagated: false,
            propagated_run_error: None,
            enclosing_result: false,
            root_refresh_fault: false,
            family_name,
            family_identity,
            variant_name,
            _symbols: symbols,
            stream_item_attribution: None,
        })
    }

    /// A host operation failure carrying the facet its OS error implements, as
    /// `ProcessError` does, so `Err(is NotFound)` matches a missing file.
    pub fn host(kind: impl Into<String>, error: &(impl HostErrorFacet + fmt::Display)) -> Self {
        Self::new(kind, error.to_string()).with_host_facet(error)
    }

    /// The OS error number a host failure carried, readable as `.errno`.
    pub fn errno(&self) -> Option<i64> {
        match self.payload.get("errno") {
            Some(Value::Int(errno)) => Some(*errno),
            _ => None,
        }
    }

    #[must_use]
    pub fn with_host_facet(mut self, error: &impl HostErrorFacet) -> Self {
        if let Some(facet) = error.host_facet() {
            self.facets.push(facet.name().to_string());
        }
        if let Some(errno) = error.os_errno() {
            self.payload.insert("errno".into(), Value::Int(errno));
        }
        self
    }

    pub fn abort(status: u8, force: bool) -> Self {
        let symbols = SymbolOwner::current().unwrap_or_default();
        Self::from_data(RuntimeErrorData {
            family: "Error".to_string(),
            variant: "Abort".to_string(),
            kind: "abort".to_string(),
            message: format!("script aborted with status {status}"),
            payload: RecordMap::new(),
            facets: Vec::new(),
            span: None,
            contexts: Vec::new(),
            propagated: false,
            propagated_run_error: None,
            enclosing_result: false,
            root_refresh_fault: false,
            cause: None,
            abort: Some(AbortSignal { status, force, shutdown: false }),
            within: None,
            family_name: Name::ERROR,
            family_identity: Name::ERROR,
            variant_name: symbols.intern("Abort"),
            _symbols: symbols,
            stream_item_attribution: None,
        })
    }

    pub(crate) fn shutdown_abort(status: u8, force: bool) -> Self {
        let mut error = Self::abort(status, force);
        error.abort = Some(AbortSignal { status, force, shutdown: true });
        error
    }

    pub fn family_name(&self) -> Name {
        self.family_name
    }

    pub(crate) fn family_identity(&self) -> Name {
        self.family_identity
    }

    pub fn variant_name(&self) -> Name {
        self.variant_name
    }

    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    pub fn with_context(mut self, context: ErrorContext) -> Self {
        self.contexts.push(context);
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AbortSignal {
    pub status: u8,
    pub force: bool,
    pub(crate) shutdown: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ErrorContext {
    pub kind: String,
    pub message: Option<String>,
    pub span: Option<Span>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RunError {
    pub kind: String,
    pub message: String,
    pub span: Option<Span>,
    pub status: Option<Box<ProcessStatus>>,
    pub contexts: Vec<ErrorContext>,
    pub cause: Option<ErrorCause>,
    /// The OS error number, when the kernel refused the operation.
    pub errno: Option<i32>,
}

impl RunError {
    pub fn new(kind: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            message: message.into(),
            span: None,
            status: None,
            contexts: Vec::new(),
            cause: None,
            errno: None,
        }
    }

    #[must_use]
    pub fn with_errno(mut self, errno: i32) -> Self {
        self.errno = Some(errno);
        self
    }

    pub fn host(kind: impl Into<String>, error: &(impl HostErrorFacet + fmt::Display)) -> Self {
        let mut failure = Self::new(kind, error.to_string());
        failure.errno = error.os_errno().and_then(|errno| i32::try_from(errno).ok());
        failure
    }

    pub fn canceled(signal: i32, status: Option<ProcessStatus>) -> Self {
        Self {
            kind: "canceled".to_string(),
            message: format!("process work was canceled by signal {signal}"),
            span: None,
            status: status.map(Box::new),
            contexts: Vec::new(),
            cause: None,
            errno: None,
        }
    }

    pub fn from_status(status: ProcessStatus) -> Self {
        let (kind, message) = run_error_status_summary(&status);
        Self {
            kind,
            message,
            span: None,
            status: Some(Box::new(status)),
            contexts: Vec::new(),
            cause: None,
            errno: None,
        }
    }

    pub fn with_span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    pub fn with_status(mut self, status: ProcessStatus) -> Self {
        self.status = Some(Box::new(status));
        self
    }

    pub fn with_context(mut self, context: ErrorContext) -> Self {
        self.contexts.push(context);
        self
    }

    pub fn variant_name(&self) -> &'static str {
        match self.kind.as_str() {
            "not-found" => "NotFound",
            "permission-denied" | "not-executable" => "PermissionDenied",
            "nonzero-exit" => "NonzeroExit",
            "unexpected-exit" => "UnexpectedExit",
            "signal" => "Signal",
            "timeout" => "Timeout",
            "canceled" => "Canceled",
            "capture-limit" => "CaptureLimit",
            "invalid-utf8" => "InvalidUtf8",
            "pipeline-failure" => "PipelineFailure",
            "exec-failure" | "exec-format" => "ExecFailure",
            "spawn" | "cgroup" | crate::runtime::confinement::KIND | crate::runtime::credentials::KIND => "Spawn",
            "io" => "Io",
            "redirection" => "Redirection",
            "nul-target" | "empty-command" => "InvalidTarget",
            _ => "Unknown",
        }
    }

    pub fn facets(&self) -> Vec<String> {
        xsh_registry::errors::process_error_facets(self.variant_name())
            .iter()
            .map(|facet| facet.name().to_string())
            .collect()
    }

    pub fn payload(&self) -> RecordMap {
        RecordMap::from([
            ("message".into(), Value::Str(self.message.as_str().into())),
            (
                "status".into(),
                self.status
                    .as_ref()
                    .map(|status| Value::Status((**status).clone()))
                    .unwrap_or(Value::Null),
            ),
        ])
    }
}

/// Whether a runtime error belongs to the checked error-family declaration.
pub fn error_family_matches(actual: Name, expected: Name) -> bool {
    actual == expected
}

/// An OS error source that maps onto the built-in error facet vocabulary.
pub trait HostErrorFacet {
    fn host_facet(&self) -> Option<ErrorFacet>;

    /// The raw OS error number, when the failure came from the kernel.
    fn os_errno(&self) -> Option<i64> {
        None
    }
}

impl HostErrorFacet for std::io::Error {
    fn host_facet(&self) -> Option<ErrorFacet> {
        Some(ErrorFacet::of_host_io(self.kind()))
    }

    fn os_errno(&self) -> Option<i64> {
        self.raw_os_error().map(i64::from)
    }
}

impl HostErrorFacet for rustix::io::Errno {
    fn host_facet(&self) -> Option<ErrorFacet> {
        std::io::Error::from(*self).host_facet()
    }

    fn os_errno(&self) -> Option<i64> {
        Some(i64::from(self.raw_os_error()))
    }
}

/// A walk failure has a facet only when the filesystem caused it.
impl HostErrorFacet for ignore::Error {
    fn host_facet(&self) -> Option<ErrorFacet> {
        self.io_error().and_then(HostErrorFacet::host_facet)
    }

    fn os_errno(&self) -> Option<i64> {
        self.io_error().and_then(HostErrorFacet::os_errno)
    }
}

pub fn error_constructor(kind: impl Into<String>, message: impl Into<String>) -> Value {
    Value::Error(Box::new(RuntimeError::new(kind, message)))
}

pub fn structured_error_constructor(
    family: impl Into<String>,
    variant: impl Into<String>,
    payload: RecordMap,
    facets: Vec<String>,
    message: impl Into<String>,
) -> Value {
    Value::Error(Box::new(RuntimeError::structured(
        family, variant, payload, facets, message,
    )))
}

pub(crate) fn identified_structured_error_constructor(
    family: impl Into<String>,
    family_identity: impl Into<String>,
    variant: impl Into<String>,
    payload: RecordMap,
    facets: Vec<String>,
    message: impl Into<String>,
) -> Value {
    Value::Error(Box::new(RuntimeError::structured_with_identity(
        family,
        family_identity,
        variant,
        payload,
        facets,
        message,
    )))
}

pub fn run_error_constructor(kind: impl Into<String>, message: impl Into<String>) -> Value {
    Value::RunError(Box::new(RunError::new(kind, message)))
}

pub fn run_error_from_status(status: ProcessStatus) -> Value {
    Value::RunError(Box::new(RunError::from_status(status)))
}

fn run_error_status_summary(status: &ProcessStatus) -> (String, String) {
    let Some(segment) = crate::runtime::process::failed_segment(status) else {
        return (
            "process-success".to_string(),
            "process completed unsuccessfully".to_string(),
        );
    };
    run_error_segment_summary(segment, status.segments.len() > 1)
}

/// Names a failed segment: a lone command by its target, a pipeline segment by
/// its index and target.
pub(crate) fn run_error_segment_label(
    segment: &crate::runtime::process::ProcessSegmentStatus,
    pipeline: bool,
) -> String {
    let target = String::from_utf8_lossy(&segment.target);
    if pipeline {
        format!("pipeline segment {} `{target}`", segment.index)
    } else {
        format!("`{target}`")
    }
}

pub(crate) fn run_error_segment_summary(
    segment: &crate::runtime::process::ProcessSegmentStatus,
    pipeline: bool,
) -> (String, String) {
    let label = run_error_segment_label(segment, pipeline);
    if let Some(kind) = &segment.error_kind {
        let message = segment
            .error_message
            .clone()
            .unwrap_or_else(|| "process execution failed".to_string());
        return (
            kind.clone(),
            format!("{label} failed to execute: {message}"),
        );
    }

    let status_text = match segment.kind {
        crate::runtime::process::ProcessSegmentStatusKind::Exit => segment.code.map_or_else(
            || "exited unsuccessfully".to_string(),
            |code| format!("exited with status {code}"),
        ),
        crate::runtime::process::ProcessSegmentStatusKind::Signal => segment.code.map_or_else(
            || "was signaled".to_string(),
            |signal| format!("was terminated by signal {signal}"),
        ),
        crate::runtime::process::ProcessSegmentStatusKind::Exec => "failed to execute".to_string(),
    };
    let kind = if pipeline {
        "pipeline-failure"
    } else {
        match segment.kind {
            crate::runtime::process::ProcessSegmentStatusKind::Exit => "nonzero-exit",
            crate::runtime::process::ProcessSegmentStatusKind::Signal => "signal",
            crate::runtime::process::ProcessSegmentStatusKind::Exec => "exec-failure",
        }
    };
    (kind.to_string(), format!("{label} {status_text}"))
}

#[cfg(test)]
mod tests {
    use super::{RecordMap, RecordShape, RuntimeError, Value};
    use crate::symbol::{Name, SymbolOwner};
    use std::collections::BTreeMap;
    use std::mem::size_of;
    use std::sync::Arc;

    fn vector_record<const N: usize>(fields: [(Arc<str>, Value); N]) -> RecordMap {
        RecordMap::from_name_values(fields.into_iter()
            .map(|(key, value)| (Name::intern(key.as_ref()), value)).collect())
    }

    #[test]
    fn record_array_keeps_sorted_last_wins_fields() {
        SymbolOwner::new().with_current(|| {
            let fields = [
                (Arc::from("zebra-array-field"), Value::Int(1)),
                (Arc::from("alpha-array-field"), Value::Int(2)),
                (Arc::from("zebra-array-field"), Value::Int(3)),
                (Arc::from("Bool"), Value::Int(4)),
                (Arc::from("alpha-array-field"), Value::Int(5)),
            ];
            let small = RecordMap::from(fields.clone());
            let vector = vector_record(fields);
            assert_eq!(small, vector);
            assert_eq!(small.get("zebra-array-field"), Some(&Value::Int(3)));
            assert_eq!(small.get("alpha-array-field"), Some(&Value::Int(5)));
            assert_eq!(small.get("Bool"), Some(&Value::Int(4)));
            let keys = |record: &RecordMap| record.keys().map(str::to_owned).collect::<Vec<_>>();
            assert_eq!(keys(&small), keys(&vector));

            let preloaded: [(Arc<str>, Value); 3] = [
                (Arc::from("Bool"), Value::Bool(true)),
                (Arc::from("Int"), Value::Int(7)),
                (Arc::from("Bool"), Value::Bool(false)),
            ];
            assert!(preloaded.iter().all(|(name, _)| Name::intern(name.as_ref()).is_preloaded()));
            let fixed = RecordMap::from(preloaded.clone());
            assert_eq!(fixed, vector_record(preloaded));
            assert_eq!(fixed.get("Bool"), Some(&Value::Bool(false)));

            let large: [(Arc<str>, Value); 9] = std::array::from_fn(|i| {
                (Arc::from(format!("array-field-{}", i % 4)), Value::Int(i as i64))
            });
            assert_eq!(RecordMap::from(large.clone()), vector_record(large));

            let empty: [(Arc<str>, Value); 0] = [];
            assert_eq!(RecordMap::from(empty.clone()), vector_record(empty));
        });
    }

    #[test]
    fn small_record_arrays_avoid_intermediate_allocation() {
        SymbolOwner::new().with_current(|| {
            // Keep the shape alive across both samples, including dynamically
            // interned names. The only differing work is temporary field storage.
            let fields = [
                (Arc::from("array-traffic-z"), Value::Int(1)),
                (Arc::from("array-traffic-a"), Value::Int(2)),
            ];
            let warm = vector_record(fields.clone());
            crate::mem_track::enable_tracking();
            // Another test that releases a name makes this thread copy its two
            // spellings again, so the smallest of several samples is the cost.
            let least_traffic = |build: fn([(Arc<str>, Value); 2]) -> RecordMap| {
                (0..64).map(|_| {
                    let sample = std::hint::black_box(fields.clone());
                    crate::mem_track::begin_stage();
                    let record = build(sample);
                    let traffic = crate::mem_track::end_stage();
                    assert_eq!(record, warm);
                    assert!(traffic.tracking_active);
                    traffic
                }).min_by_key(|traffic| traffic.alloc_bytes).expect("samples were taken")
            };
            let vector_traffic = least_traffic(vector_record);
            let small_traffic = least_traffic(RecordMap::from);
            assert_eq!(small_traffic.alloc_count + 1, vector_traffic.alloc_count,
                "small record array must save its field Vec allocation");
            assert!(small_traffic.alloc_bytes < vector_traffic.alloc_bytes);
        });
    }

    #[test]
    fn record_storage_preserves_fields_when_extended() {
        SymbolOwner::new().with_current(|| {
            let mut record = RecordMap::from([(Arc::from("a"), Value::Int(1))]);
            let storage_len = |record: &RecordMap| match record {
                RecordMap::Dynamic(fields) => fields.len(),
                RecordMap::Shaped { values, .. } => values.len(),
            };
            assert_eq!((storage_len(&record), record.get("a")), (1, Some(&Value::Int(1))));
            record.insert(Arc::from("b"), Value::Int(2));
            assert_eq!(storage_len(&record), 2);
            assert_eq!(record.into_iter().collect::<Vec<_>>(), vec![
                (Arc::from("a"), Value::Int(1)),
                (Arc::from("b"), Value::Int(2)),
            ]);
        });
    }

    #[test]
    fn shaped_records_support_name_lookup() {
        let owner = SymbolOwner::new();
        let (shape, name) = owner.with_current(|| {
            let shape = RecordShape::new(
                (0..8)
                    .map(|index| Arc::<str>::from(format!("field{index}")))
                    .collect(),
            );
            let name = crate::symbol::Name::intern("field7");
            (shape, name)
        });
        let record = RecordMap::shaped(&shape, (0..8).map(Value::Int).collect());

        assert_eq!(record.get_name(name), Some(&Value::Int(7)));
    }

    #[test]
    fn shaped_records_retain_fields_owned_by_the_producer() {
        let producer = SymbolOwner::new();
        let field = producer.intern("record_field_owned_only_by_producer_63");
        let consumer = SymbolOwner::new();
        let record = consumer.with_current(|| producer.with_current(|| {
            RecordMap::from_name_values(vec![(field, Value::Int(63))])
        }));
        drop(producer);

        assert_eq!(field.as_str(), "record_field_owned_only_by_producer_63");
        let reader = SymbolOwner::new();
        let name = reader.intern("record_field_owned_only_by_producer_63");
        assert_eq!(name, field);
        assert_eq!(record.get_name(name), Some(&Value::Int(63)));
    }

    #[test]
    fn dynamic_record_shapes_are_reclaimed_after_each_owner_drops() {
        for iteration in 0..8 {
            let owner = SymbolOwner::new();
            let shape = owner.with_current(|| {
                let shape = RecordShape::new(vec![Arc::from(format!("field_{iteration}"))]);
                let _record = RecordMap::shaped(&shape, vec![Value::Int(iteration)]);
                shape
            });
            let weak = Arc::downgrade(&shape.data);
            drop(shape);
            drop(owner);
            assert!(weak.upgrade().is_none());
        }
    }

    #[test]
    fn preloaded_record_shapes_remain_interned_after_records_drop() {
        let first = RecordMap::from_name_values(vec![(Name::BOOL, Value::Bool(true))]);
        let RecordMap::Shaped {
            shape: first_shape, ..
        } = &first
        else {
            panic!("preloaded fixed record must use a dense shape");
        };
        let weak = Arc::downgrade(first_shape);
        drop(first);

        let second = RecordMap::from_name_values(vec![(Name::BOOL, Value::Bool(false))]);
        let RecordMap::Shaped {
            shape: second_shape,
            ..
        } = &second
        else {
            panic!("preloaded fixed record must use a dense shape");
        };
        let retained = weak
            .upgrade()
            .expect("preloaded record shapes stay cached for steady-state reuse");
        assert!(Arc::ptr_eq(&retained, second_shape));
    }

    #[test]
    fn record_maps_intern_sorted_shapes_and_keep_dense_fields_on_mutation() {
        SymbolOwner::new().with_current(|| {
            let first = RecordMap::from(BTreeMap::from([
                (Arc::from("z"), Value::Int(3)),
                (Arc::from("a"), Value::Int(1)),
            ]));
            let mut second = RecordMap::from([
                (Arc::from("a"), Value::Int(1)),
                (Arc::from("z"), Value::Int(3)),
            ]);

            let (
                RecordMap::Shaped {
                    shape: first_shape, ..
                },
                RecordMap::Shaped {
                    shape: second_shape,
                    ..
                },
            ) = (&first, &second)
            else {
                panic!("fixed records must use dense shapes");
            };
            assert!(Arc::ptr_eq(first_shape, second_shape));
            assert_eq!(
                first.keys().collect::<Vec<_>>(),
                vec!["a", "z"],
                "record rendering order remains deterministic",
            );

            *second.get_mut("a").expect("field exists") = Value::Int(2);
            assert_eq!(first.get("a"), Some(&Value::Int(1)));
            assert_eq!(second.get("a"), Some(&Value::Int(2)));
            assert!(matches!(second, RecordMap::Shaped { .. }));
        });
    }

    #[test]
    fn extending_a_record_uses_the_dynamic_path() {
        SymbolOwner::new().with_current(|| {
            let mut record = RecordMap::from([(Arc::from("a"), Value::Int(1))]);
            assert_eq!(
                record.insert(Arc::from("a"), Value::Int(2)),
                Some(Value::Int(1))
            );
            assert!(matches!(record, RecordMap::Shaped { .. }));
            record.insert(Arc::from("b"), Value::Int(2));

            assert!(matches!(record, RecordMap::Dynamic(_)));
            assert_eq!(record.keys().collect::<Vec<_>>(), vec!["a", "b"]);
            assert_eq!(
                record,
                RecordMap::from([
                    (Arc::from("a"), Value::Int(2)),
                    (Arc::from("b"), Value::Int(2)),
                ]),
                "record equality ignores the internal storage choice",
            );
        });
    }

    #[test]
    fn value_layout_stays_within_the_compact_runtime_budget() {
        // Tag values retain one shared wire-mapping pointer alongside their
        // nominal name and fields; the compact enum budget includes that word.
        assert_eq!(size_of::<Value>(), 56);
        assert_eq!(
            size_of::<Option<Arc<crate::sema::wire_enums::WireEnumMapping>>>(),
            8
        );
    }

    #[test]
    fn runtime_errors_cache_compact_family_and_variant_names() {
        SymbolOwner::new().with_current(|| {
            let error = RuntimeError::structured(
                "FsError",
                "NotFound",
                RecordMap::new(),
                Vec::new(),
                "missing",
            );

            assert_eq!(error.family_name(), crate::symbol::Name::intern("FsError"));
            assert_eq!(
                error.variant_name(),
                crate::symbol::Name::intern("NotFound")
            );
            assert_eq!(error.family_identity(), crate::symbol::Name::intern("FsError"));
        });
    }

    #[test]
    fn runtime_error_display_family_is_separate_from_declaration_identity() {
        SymbolOwner::new().with_current(|| {
            let error = RuntimeError::structured_with_identity(
                "HelperError",
                "helper.xsh.HelperError",
                "Failed",
                RecordMap::new(),
                Vec::new(),
                "failed",
            );

            assert_eq!(error.family, "HelperError");
            assert_eq!(error.family_name(), crate::symbol::Name::intern("HelperError"));
            assert_eq!(
                error.family_identity(),
                crate::symbol::Name::intern("helper.xsh.HelperError")
            );
        });
    }

    #[test]
    fn runtime_errors_own_dynamic_names_without_an_active_symbol_owner() {
        let error = RuntimeError::new("dynamic-session-error", "session helper failed");

        assert_eq!(error.variant_name().as_str(), "dynamic-session-error");
    }
}
