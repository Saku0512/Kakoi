use semver::Version;
use std::io::Write as _;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap},
    ffi::OsString,
    fmt, fs, io,
    ops::Range,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    str::FromStr,
};
use toml_edit::{DocumentMut, Item, Value};

const MANIFEST: &str = "Kakoi.toml";
const EDITION: &str = "0.4.0";

#[derive(Debug)]
pub(crate) struct ProjectError {
    pub file: PathBuf,
    pub span: Option<Range<usize>>,
    pub message: String,
    pub code: Option<&'static str>,
    pub phase: Option<u8>,
}

impl ProjectError {
    fn new(
        file: impl Into<PathBuf>,
        span: Option<Range<usize>>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            file: file.into(),
            span,
            message: message.into(),
            code: None,
            phase: None,
        }
    }

    fn source(file: impl Into<PathBuf>, diagnostic: kakoi_core::Diagnostic) -> Self {
        Self {
            file: file.into(),
            span: Some(diagnostic.span.0..diagnostic.span.1),
            message: diagnostic.message,
            code: Some(diagnostic.code),
            phase: (diagnostic.phase != 0).then_some(diagnostic.phase),
        }
    }

    fn syntax(
        file: impl Into<PathBuf>,
        span: Option<Range<usize>>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            file: file.into(),
            span,
            message: message.into(),
            code: Some("SyntaxError"),
            phase: Some(2),
        }
    }

    fn declaration(
        file: impl Into<PathBuf>,
        span: Option<Range<usize>>,
        code: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            file: file.into(),
            span,
            message: message.into(),
            code: Some(code),
            phase: Some(4),
        }
    }

    fn operation(
        file: impl Into<PathBuf>,
        span: Option<Range<usize>>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            file: file.into(),
            span,
            message: message.into(),
            code: Some("InvalidOperation"),
            phase: Some(5),
        }
    }

    fn io(file: impl Into<PathBuf>, error: io::Error) -> Self {
        let file = file.into();
        Self::new(file.clone(), None, format!("{}: {error}", file.display()))
    }
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Package {
    pub name: String,
    pub version: Version,
    pub edition: String,
}

#[derive(Clone, Debug)]
pub(crate) struct Dependency {
    pub path: PathBuf,
    pub span: Option<Range<usize>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Manifest {
    pub path: PathBuf,
    pub package: Package,
    pub dependencies: BTreeMap<String, Dependency>,
}

fn item_span(item: &Item) -> Option<Range<usize>> {
    item.span().or(Some(0..0))
}

fn package_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|c| c.is_ascii_lowercase())
        && bytes.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

fn required_string(
    file: &Path,
    table: &toml_edit::Table,
    key: &str,
) -> Result<String, ProjectError> {
    let Some(item) = table.get(key) else {
        return Err(ProjectError::new(
            file,
            table.span().or(Some(0..0)),
            format!("missing required [package] key '{key}'"),
        ));
    };
    item.as_str().map(str::to_owned).ok_or_else(|| {
        ProjectError::new(
            file,
            item_span(item),
            format!("[package].{key} must be a string"),
        )
    })
}

pub(crate) fn parse_manifest(path: PathBuf, source: &str) -> Result<Manifest, ProjectError> {
    let document = DocumentMut::from_str(source).map_err(|error| {
        ProjectError::new(&path, error.span(), format!("invalid TOML: {error}"))
    })?;
    for (key, item) in document.iter() {
        if !matches!(key, "package" | "dependencies") {
            return Err(ProjectError::new(
                &path,
                item_span(item),
                format!("unknown table or top-level key '{key}'"),
            ));
        }
    }
    let package_item = document
        .get("package")
        .ok_or_else(|| ProjectError::new(&path, Some(0..0), "missing required [package] table"))?;
    let package_table = package_item.as_table().ok_or_else(|| {
        ProjectError::new(&path, item_span(package_item), "[package] must be a table")
    })?;
    for (key, item) in package_table.iter() {
        if !matches!(key, "name" | "version" | "edition") {
            return Err(ProjectError::new(
                &path,
                item_span(item),
                format!("unknown key '[package].{key}'"),
            ));
        }
    }
    let name = required_string(&path, package_table, "name")?;
    if !package_name(&name) {
        return Err(ProjectError::new(
            &path,
            package_table.get("name").and_then(item_span),
            "package name must start with a lowercase ASCII letter and contain only lowercase ASCII letters, digits, or '_'",
        ));
    }
    let raw_version = required_string(&path, package_table, "version")?;
    let version = Version::parse(&raw_version).map_err(|_| {
        ProjectError::new(
            &path,
            package_table.get("version").and_then(item_span),
            "package version must be a complete SemVer 2.0.0 version",
        )
    })?;
    let edition = required_string(&path, package_table, "edition")?;
    if edition != EDITION {
        return Err(ProjectError::new(
            &path,
            package_table.get("edition").and_then(item_span),
            format!("unsupported language edition '{edition}'; expected '{EDITION}'"),
        ));
    }

    let mut dependencies = BTreeMap::new();
    if let Some(item) = document.get("dependencies") {
        let table = item.as_table().ok_or_else(|| {
            ProjectError::new(&path, item_span(item), "[dependencies] must be a table")
        })?;
        for (name, dependency) in table.iter() {
            if !package_name(name) {
                return Err(ProjectError::new(
                    &path,
                    item_span(dependency),
                    format!("dependency name '{name}' is not a valid package name"),
                ));
            }
            let Some(inline) = dependency.as_value().and_then(Value::as_inline_table) else {
                return Err(ProjectError::new(
                    &path,
                    item_span(dependency),
                    format!("dependency '{name}' must be an inline table {{ path = \"...\" }}"),
                ));
            };
            for key in inline.get_values().into_iter().map(|(key, _)| key) {
                if key.iter().map(|part| part.get()).collect::<String>() != "path" {
                    return Err(ProjectError::new(
                        &path,
                        inline.span().or(Some(0..0)),
                        format!("unknown key in dependency '{name}'; only 'path' is supported"),
                    ));
                }
            }
            if inline.len() != 1 {
                return Err(ProjectError::new(
                    &path,
                    inline.span().or(Some(0..0)),
                    format!("dependency '{name}' must contain exactly one 'path' key"),
                ));
            }
            let dependency_path = inline.get("path").and_then(Value::as_str).ok_or_else(|| {
                ProjectError::new(
                    &path,
                    inline.span().or(Some(0..0)),
                    format!("dependency '{name}' path must be a string"),
                )
            })?;
            dependencies.insert(
                name.to_owned(),
                Dependency {
                    path: PathBuf::from(dependency_path),
                    span: inline.span().or(Some(0..0)),
                },
            );
        }
    }
    Ok(Manifest {
        path,
        package: Package {
            name,
            version,
            edition,
        },
        dependencies,
    })
}

pub(crate) fn discover_manifest(
    cwd: &Path,
    explicit: Option<PathBuf>,
) -> Result<PathBuf, ProjectError> {
    if let Some(path) = explicit {
        let path = if path.is_dir() {
            path.join(MANIFEST)
        } else {
            path
        };
        return path
            .canonicalize()
            .map_err(|error| ProjectError::io(path, error));
    }
    let mut directory = cwd
        .canonicalize()
        .map_err(|error| ProjectError::io(cwd, error))?;
    loop {
        let candidate = directory.join(MANIFEST);
        if candidate.is_file() {
            return candidate
                .canonicalize()
                .map_err(|error| ProjectError::io(candidate, error));
        }
        if !directory.pop() {
            return Err(ProjectError::new(
                cwd,
                None,
                "could not find Kakoi.toml in this directory or any parent",
            ));
        }
    }
}

#[derive(Debug)]
pub(crate) struct PackageGraph {
    pub root: PathBuf,
    pub packages: BTreeMap<PathBuf, Manifest>,
    pub names: HashMap<String, PathBuf>,
}

impl PackageGraph {
    pub(crate) fn load(root_manifest: &Path) -> Result<Self, ProjectError> {
        let root = root_manifest
            .canonicalize()
            .map_err(|error| ProjectError::io(root_manifest, error))?;
        let mut graph = Self {
            root: root.clone(),
            packages: BTreeMap::new(),
            names: HashMap::new(),
        };
        let mut active = Vec::new();
        graph.load_one(root, &mut active, None)?;
        Ok(graph)
    }

    fn load_one(
        &mut self,
        path: PathBuf,
        active: &mut Vec<PathBuf>,
        edge: Option<(PathBuf, Option<Range<usize>>)>,
    ) -> Result<(), ProjectError> {
        if let Some(start) = active.iter().position(|entry| entry == &path) {
            let mut names = active[start..]
                .iter()
                .filter_map(|entry| self.packages.get(entry))
                .map(|manifest| manifest.package.name.as_str())
                .collect::<Vec<_>>();
            names.push(
                self.packages
                    .get(&path)
                    .map_or("<unknown>", |manifest| manifest.package.name.as_str()),
            );
            let (file, span) = edge.unwrap_or_else(|| (path.clone(), None));
            return Err(ProjectError::declaration(
                file,
                span,
                "DependencyCycle",
                format!("package dependency cycle: {}", names.join(" -> ")),
            ));
        }
        if self.packages.contains_key(&path) {
            return Ok(());
        }
        let source = fs::read_to_string(&path).map_err(|error| ProjectError::io(&path, error))?;
        let manifest = parse_manifest(path.clone(), &source)?;
        let root = path.parent().expect("manifest has parent");
        for reserved in [root.join("src/tests.koi"), root.join("src/tests")] {
            match fs::symlink_metadata(&reserved) {
                Ok(_) => {
                    return Err(ProjectError::new(
                        reserved,
                        None,
                        "src/tests.koi and src/tests/ are reserved for the test namespace",
                    ));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(ProjectError::io(reserved, error)),
            }
        }
        if let Some(prior) = self.names.get(&manifest.package.name) {
            if prior != &path {
                return Err(ProjectError::new(
                    &path,
                    None,
                    format!(
                        "duplicate package name '{}' at {} and {}",
                        manifest.package.name,
                        prior.display(),
                        path.display()
                    ),
                ));
            }
        }
        self.names
            .insert(manifest.package.name.clone(), path.clone());
        let dependencies = manifest.dependencies.clone();
        self.packages.insert(path.clone(), manifest);
        active.push(path.clone());
        let directory = path.parent().expect("manifest has parent");
        for (expected, dependency) in dependencies {
            let manifest_path = directory.join(&dependency.path).join(MANIFEST);
            let canonical = manifest_path
                .canonicalize()
                .map_err(|error| ProjectError::io(&manifest_path, error))?;
            self.load_one(
                canonical.clone(),
                active,
                Some((path.clone(), dependency.span.clone())),
            )?;
            let actual = &self.packages[&canonical].package.name;
            if &expected != actual {
                return Err(ProjectError::new(
                    &path,
                    dependency.span,
                    format!("dependency key '{expected}' does not match package name '{actual}'"),
                ));
            }
        }
        active.pop();
        Ok(())
    }
}

#[derive(Debug)]
pub(crate) struct Scaffold {
    pub directory: PathBuf,
    pub name: Option<String>,
    pub library: bool,
    pub initialize: bool,
}

const BINARY_SOURCE: &str = "fn main() {\n    print(\"Hello, world!\");\n}\n";
const LIBRARY_SOURCE: &str = "pub fn add(left: int, right: int) -> int {\n    return left + right;\n}\n\ntest fn adds_two_numbers() {\n    assert_eq(add(2, 2), 4);\n}\n";

fn scaffold_contents(name: &str, library: bool) -> [(PathBuf, String); 3] {
    let manifest = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"{EDITION}\"\n\n[dependencies]\n"
    );
    [
        (PathBuf::from(MANIFEST), manifest),
        (
            PathBuf::from(if library {
                "src/lib.koi"
            } else {
                "src/main.koi"
            }),
            if library {
                LIBRARY_SOURCE
            } else {
                BINARY_SOURCE
            }
            .to_owned(),
        ),
        (PathBuf::from(".gitignore"), "/target/\n".to_owned()),
    ]
}

fn write_scaffold(directory: &Path, contents: &[(PathBuf, String); 3]) -> io::Result<()> {
    for (relative, body) in contents {
        let path = directory.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, body)?;
    }
    Ok(())
}

pub(crate) fn scaffold(request: Scaffold) -> Result<(), ProjectError> {
    let inferred = request
        .directory
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let name = request.name.as_deref().unwrap_or(inferred);
    if !package_name(name) {
        return Err(ProjectError::new(
            &request.directory,
            None,
            "project directory is not a valid package name; pass --name with a lowercase package name",
        ));
    }
    let contents = scaffold_contents(name, request.library);
    if request.initialize {
        let root_metadata = fs::symlink_metadata(&request.directory)
            .map_err(|error| ProjectError::io(&request.directory, error))?;
        if root_metadata.file_type().is_symlink() || !root_metadata.is_dir() {
            return Err(ProjectError::new(
                &request.directory,
                None,
                "kakoi init requires an existing non-symlink directory",
            ));
        }
        for (relative, _) in &contents {
            let destination = request.directory.join(relative);
            match fs::symlink_metadata(&destination) {
                Ok(_) => {
                    return Err(ProjectError::new(
                        destination,
                        None,
                        format!("refusing to overwrite '{}'", relative.display()),
                    ));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(ProjectError::io(destination, error)),
            }
            if let Some(parent) = destination
                .parent()
                .filter(|parent| *parent != request.directory)
            {
                match fs::symlink_metadata(parent) {
                    Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                        return Err(ProjectError::new(
                            parent,
                            None,
                            "refusing to initialize through a non-directory or symlink parent",
                        ));
                    }
                    Ok(_) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(ProjectError::io(parent, error)),
                }
            }
        }
        let stage = request
            .directory
            .join(format!(".kakoi-init-{}", std::process::id()));
        if let Err(error) = fs::create_dir(&stage).and_then(|()| write_scaffold(&stage, &contents))
        {
            let _ = fs::remove_dir_all(&stage);
            return Err(ProjectError::io(&request.directory, error));
        }
        let mut created = Vec::new();
        let mut created_directories = Vec::new();
        for (relative, _) in &contents {
            let destination = request.directory.join(relative);
            if let Some(parent) = destination
                .parent()
                .filter(|parent| *parent != request.directory)
            {
                if !parent.exists() {
                    if let Err(error) = fs::create_dir(parent) {
                        for path in created.into_iter().rev() {
                            let _ = fs::remove_file(path);
                        }
                        for path in created_directories.into_iter().rev() {
                            let _ = fs::remove_dir(path);
                        }
                        let _ = fs::remove_dir_all(&stage);
                        return Err(ProjectError::io(destination, error));
                    }
                    created_directories.push(parent.to_path_buf());
                } else if fs::symlink_metadata(parent)
                    .is_ok_and(|metadata| metadata.file_type().is_symlink() || !metadata.is_dir())
                {
                    for path in created.into_iter().rev() {
                        let _ = fs::remove_file(path);
                    }
                    for path in created_directories.into_iter().rev() {
                        let _ = fs::remove_dir(path);
                    }
                    let _ = fs::remove_dir_all(&stage);
                    return Err(ProjectError::new(
                        parent,
                        None,
                        "refusing to initialize through a non-directory or symlink parent",
                    ));
                }
            }
            if let Err(error) = fs::rename(stage.join(relative), &destination) {
                for path in created.into_iter().rev() {
                    let _ = fs::remove_file(path);
                }
                for path in created_directories.into_iter().rev() {
                    let _ = fs::remove_dir(path);
                }
                let _ = fs::remove_dir_all(&stage);
                return Err(ProjectError::io(destination, error));
            }
            created.push(destination);
        }
        let _ = fs::remove_dir_all(stage);
        return Ok(());
    }

    match fs::symlink_metadata(&request.directory) {
        Ok(_) => {
            return Err(ProjectError::new(
                &request.directory,
                None,
                "kakoi new destination already exists",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(ProjectError::io(&request.directory, error)),
    }
    let parent = request.directory.parent().unwrap_or(Path::new("."));
    let stage = parent.join(format!(".kakoi-new-{}", std::process::id()));
    match fs::symlink_metadata(&stage) {
        Ok(_) => {
            return Err(ProjectError::new(
                stage,
                None,
                "temporary scaffold path already exists",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(ProjectError::io(stage, error)),
    }
    if let Err(error) = fs::create_dir(&stage).and_then(|()| write_scaffold(&stage, &contents)) {
        let _ = fs::remove_dir_all(&stage);
        return Err(ProjectError::io(&request.directory, error));
    }
    if let Err(error) = fs::rename(&stage, &request.directory) {
        let _ = fs::remove_dir_all(&stage);
        return Err(ProjectError::io(&request.directory, error));
    }
    Ok(())
}

pub(crate) fn scaffold_command(args: &[OsString]) -> Option<Result<(), ProjectError>> {
    let command = args.first()?.to_str()?;
    if !matches!(command, "new" | "init") {
        return None;
    }
    let initialize = command == "init";
    let mut directory = if initialize {
        match std::env::current_dir() {
            Ok(path) => Some(path),
            Err(error) => return Some(Err(ProjectError::io(".", error))),
        }
    } else {
        None
    };
    let mut name = None;
    let mut library = false;
    let mut position = 1;
    while position < args.len() {
        match args[position].to_str() {
            Some("--lib") if !library => library = true,
            Some("--name") if name.is_none() => {
                position += 1;
                let Some(value) = args.get(position).and_then(|value| value.to_str()) else {
                    return Some(Err(ProjectError::new(
                        ".",
                        None,
                        "expected a package name after --name",
                    )));
                };
                name = Some(value.to_owned());
            }
            Some(value) if !initialize && directory.is_none() && !value.starts_with('-') => {
                directory = Some(PathBuf::from(&args[position]));
            }
            _ => {
                return Some(Err(ProjectError::new(
                    ".",
                    None,
                    "usage: kakoi new PATH [--lib] [--name NAME] | kakoi init [--lib] [--name NAME]",
                )));
            }
        }
        position += 1;
    }
    let Some(directory) = directory else {
        return Some(Err(ProjectError::new(
            ".",
            None,
            "usage: kakoi new PATH [--lib] [--name NAME]",
        )));
    };
    Some(scaffold(Scaffold {
        directory,
        name,
        library,
        initialize,
    }))
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct ModuleId {
    package: String,
    module: String,
}

impl ModuleId {
    fn label(&self) -> String {
        if self.module.is_empty() {
            self.package.clone()
        } else {
            format!("{}::{}", self.package, self.module)
        }
    }
}

#[derive(Clone, Debug)]
struct UseDecl {
    path: Vec<String>,
    alias: Option<String>,
    span: Range<usize>,
}

#[derive(Clone, Debug)]
struct Declaration {
    name: String,
    public: bool,
    private_fields: Option<BTreeSet<String>>,
    parameter_types: Vec<Vec<String>>,
    result_type: Option<Vec<String>>,
    alias_type: Option<Vec<String>>,
}

#[derive(Clone, Debug)]
struct Surface {
    id: ModuleId,
    manifest: PathBuf,
    path: PathBuf,
    source: String,
    uses: Vec<UseDecl>,
    declarations: BTreeMap<String, Declaration>,
    public_spans: Vec<Range<usize>>,
    test_spans: Vec<Range<usize>>,
    member_spans: Vec<Range<usize>>,
}

#[derive(Clone, Debug)]
struct ResolvedUse {
    binding: String,
    target: ModuleId,
    symbol: Option<String>,
    span: Range<usize>,
}

#[derive(Clone, Debug)]
struct ModuleRecord {
    surface: Surface,
    imports: Vec<ResolvedUse>,
}

fn private_struct_identity(
    record: &ModuleRecord,
    records: &BTreeMap<ModuleId, ModuleRecord>,
    name: &str,
) -> Option<(BTreeSet<String>, String)> {
    fn resolve(
        record: &ModuleRecord,
        records: &BTreeMap<ModuleId, ModuleRecord>,
        name: &str,
        active: &mut BTreeSet<(ModuleId, String)>,
    ) -> Option<(BTreeSet<String>, String)> {
        if !active.insert((record.surface.id.clone(), name.to_owned())) {
            return None;
        }
        if let Some(declaration) = record.surface.declarations.get(name) {
            if let Some(fields) = declaration
                .private_fields
                .as_ref()
                .filter(|fields| !fields.is_empty())
            {
                return Some((fields.clone(), record.surface.id.label()));
            }
            if let Some(base) = &declaration.alias_type {
                if let Some(identity) = resolve_reference(record, records, base, active) {
                    return Some(identity);
                }
            }
        }
        let import = record
            .imports
            .iter()
            .find(|import| import.binding == name)?;
        let symbol = import.symbol.as_ref()?;
        resolve(records.get(&import.target)?, records, symbol, active)
    }

    fn resolve_reference(
        record: &ModuleRecord,
        records: &BTreeMap<ModuleId, ModuleRecord>,
        path: &[String],
        active: &mut BTreeSet<(ModuleId, String)>,
    ) -> Option<(BTreeSet<String>, String)> {
        match path {
            [name] => resolve(record, records, name, active),
            [module, name] => {
                let import = record
                    .imports
                    .iter()
                    .find(|import| import.binding == *module && import.symbol.is_none())?;
                resolve(records.get(&import.target)?, records, name, active)
            }
            _ => None,
        }
    }

    resolve(record, records, name, &mut BTreeSet::new())
}

fn private_struct_reference(
    record: &ModuleRecord,
    records: &BTreeMap<ModuleId, ModuleRecord>,
    path: &[String],
) -> Option<(BTreeSet<String>, String)> {
    match path {
        [name] => private_struct_identity(record, records, name),
        [module, name] => {
            let import = record
                .imports
                .iter()
                .find(|import| import.binding == *module && import.symbol.is_none())?;
            private_struct_identity(records.get(&import.target)?, records, name)
        }
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Target {
    Main,
    Bin(String),
    Library,
    Test(String),
}

#[derive(Debug)]
pub(crate) struct CompiledProject {
    pub source: String,
    pub units: Vec<ProjectUnit>,
}

#[derive(Debug)]
pub(crate) struct ProjectUnit {
    pub generated: Range<usize>,
    pub file: PathBuf,
    pub package: String,
    pub module: String,
    pub source: String,
    map: Vec<SourceMapSegment>,
}

#[derive(Clone, Debug)]
struct SourceMapSegment {
    generated: Range<usize>,
    original: Range<usize>,
}

#[derive(Debug)]
struct RewrittenSource {
    source: String,
    map: Vec<SourceMapSegment>,
}

#[derive(Clone, Debug)]
struct LocalValueRange {
    declaration: Range<usize>,
    scope: Range<usize>,
}

fn local_value_ranges(tokens: &[&kakoi_core::Token<'_>]) -> BTreeMap<String, Vec<LocalValueRange>> {
    let mut braces = BTreeMap::new();
    let mut stack = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        match token.raw {
            "{" => stack.push(index),
            "}" => {
                if let Some(open) = stack.pop() {
                    braces.insert(open, index);
                }
            }
            _ => {}
        }
    }
    let enclosing_end = |index: usize| {
        braces
            .iter()
            .filter(|(open, close)| **open < index && index < **close)
            .max_by_key(|(open, _)| **open)
            .map(|(_, close)| tokens[*close].span.0)
            .unwrap_or_else(|| tokens.last().map_or(0, |token| token.span.1))
    };
    let mut ranges = BTreeMap::<String, Vec<LocalValueRange>>::new();
    for (index, token) in tokens.iter().enumerate() {
        if token.raw == "fn" {
            let Some(open_paren) = (index + 2..tokens.len()).find(|&i| tokens[i].raw == "(") else {
                continue;
            };
            let mut parens = 1usize;
            let mut close_paren = open_paren + 1;
            while close_paren < tokens.len() && parens > 0 {
                match tokens[close_paren].raw {
                    "(" => parens += 1,
                    ")" => parens -= 1,
                    _ => {}
                }
                close_paren += 1;
            }
            let Some(body) = (close_paren..tokens.len()).find(|&i| tokens[i].raw == "{") else {
                continue;
            };
            let Some(&close) = braces.get(&body) else {
                continue;
            };
            for cursor in open_paren + 1..close_paren.saturating_sub(1) {
                if tokens[cursor].kind == kakoi_core::Kind::Word
                    && tokens.get(cursor + 1).is_some_and(|next| next.raw == ":")
                    && (cursor == open_paren + 1
                        || tokens.get(cursor - 1).is_some_and(|prior| prior.raw == ","))
                {
                    ranges
                        .entry(tokens[cursor].raw.to_owned())
                        .or_default()
                        .push(LocalValueRange {
                            declaration: tokens[cursor].span.0..tokens[cursor].span.1,
                            scope: tokens[body].span.1..tokens[close].span.0,
                        });
                }
            }
        } else if token.raw == "let" {
            let mut name = index + 1;
            if tokens.get(name).is_some_and(|next| next.raw == "mut") {
                name += 1;
            }
            let Some(binding) = tokens
                .get(name)
                .filter(|token| token.kind == kakoi_core::Kind::Word)
            else {
                continue;
            };
            let start = (name + 1..tokens.len())
                .find(|&cursor| tokens[cursor].raw == ";")
                .map_or(binding.span.1, |cursor| tokens[cursor].span.1);
            ranges
                .entry(binding.raw.to_owned())
                .or_default()
                .push(LocalValueRange {
                    declaration: binding.span.0..binding.span.1,
                    scope: start..enclosing_end(index),
                });
        } else if token.raw == "for" && tokens.get(index + 1).is_some_and(|next| next.raw == "(") {
            let Some(binding) = tokens
                .get(index + 2)
                .filter(|token| token.kind == kakoi_core::Kind::Word)
            else {
                continue;
            };
            let Some(body) = (index + 3..tokens.len()).find(|&i| tokens[i].raw == "{") else {
                continue;
            };
            let Some(&close) = braces.get(&body) else {
                continue;
            };
            ranges
                .entry(binding.raw.to_owned())
                .or_default()
                .push(LocalValueRange {
                    declaration: binding.span.0..binding.span.1,
                    scope: tokens[body].span.1..tokens[close].span.0,
                });
        }
    }
    ranges
}

fn wrapped_word_before(tokens: &[&kakoi_core::Token<'_>], end: usize) -> Option<usize> {
    let last = end.checked_sub(1)?;
    if tokens[last].kind == kakoi_core::Kind::Word {
        return Some(last);
    }
    if tokens[last].raw != ")" {
        return None;
    }

    let mut depth = 0usize;
    for open in (0..=last).rev() {
        match tokens[open].raw {
            ")" => depth += 1,
            "(" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    if open > 0 && tokens[open - 1].kind == kakoi_core::Kind::Word {
                        return (tokens[open - 1].raw == "base")
                            .then(|| wrapped_word_in(tokens, open + 1, last))
                            .flatten();
                    }
                    return wrapped_word_in(tokens, open + 1, last);
                }
            }
            _ => {}
        }
    }
    None
}

fn wrapped_word_in(tokens: &[&kakoi_core::Token<'_>], start: usize, end: usize) -> Option<usize> {
    if end == start + 1 && tokens[start].kind == kakoi_core::Kind::Word {
        return Some(start);
    }
    if end >= start + 4
        && tokens[start].raw == "base"
        && tokens[start + 1].raw == "("
        && tokens[end - 1].raw == ")"
    {
        return wrapped_word_in(tokens, start + 2, end - 1);
    }
    if end <= start + 1 || tokens[start].raw != "(" || tokens[end - 1].raw != ")" {
        return None;
    }

    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().take(end).skip(start) {
        match token.raw {
            "(" => depth += 1,
            ")" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 && index != end - 1 {
                    return None;
                }
            }
            _ => {}
        }
    }
    (depth == 0)
        .then(|| wrapped_word_in(tokens, start + 1, end - 1))
        .flatten()
}

fn grouping_parenthesis(tokens: &[&kakoi_core::Token<'_>], open: usize) -> bool {
    if open == 0 {
        return true;
    }
    let previous = tokens[open - 1];
    previous.kind != kakoi_core::Kind::Word && !matches!(previous.raw, ")" | "]" | "}")
}

fn type_reference(tokens: &[&kakoi_core::Token<'_>], start: usize) -> Option<Vec<String>> {
    let first = tokens
        .get(start)
        .filter(|token| token.kind == kakoi_core::Kind::Word)?;
    let mut path = vec![first.raw.to_owned()];
    let mut cursor = start + 1;
    while tokens.get(cursor).is_some_and(|token| token.raw == "::") {
        let component = tokens
            .get(cursor + 1)
            .filter(|token| token.kind == kakoi_core::Kind::Word)?;
        path.push(component.raw.to_owned());
        cursor += 2;
    }
    Some(path)
}

fn primitive_type(name: &str) -> bool {
    matches!(
        name,
        "int"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "float"
            | "rational"
            | "bool"
            | "char"
            | "string"
            | "void"
    )
}

impl ProjectUnit {
    fn localize(&self, span: kakoi_core::Span) -> kakoi_core::Span {
        let local = kakoi_core::Span(
            span.0.saturating_sub(self.generated.start),
            span.1.saturating_sub(self.generated.start),
        );
        kakoi_core::Span(
            self.map_offset(local.0, false),
            self.map_offset(local.1, true),
        )
    }

    fn map_offset(&self, offset: usize, end: bool) -> usize {
        let segment = self
            .map
            .iter()
            .find(|segment| {
                segment.generated.contains(&offset) || (end && offset == segment.generated.end)
            })
            .or_else(|| self.map.last());
        let Some(segment) = segment else {
            return offset.min(self.source.len());
        };
        if segment.generated.len() == segment.original.len() {
            return (segment.original.start
                + offset
                    .saturating_sub(segment.generated.start)
                    .min(segment.original.len()))
            .min(self.source.len());
        }
        if end {
            segment.original.end.min(self.source.len())
        } else {
            segment.original.start.min(self.source.len())
        }
    }
}

#[derive(Clone, Debug)]
struct ProjectDiagnostic {
    file: PathBuf,
    source: String,
    package: String,
    module: String,
    diagnostic: kakoi_core::Diagnostic,
    cross_file: Vec<crate::diagnostics::ProjectRelated>,
}

impl CompiledProject {
    fn localized(&self, errors: &[kakoi_core::Diagnostic]) -> Vec<ProjectDiagnostic> {
        let mut diagnostics = Vec::new();
        for error in errors {
            let Some(unit) = self
                .units
                .iter()
                .find(|unit| unit.generated.contains(&error.span.0))
                .or_else(|| self.units.last())
            else {
                continue;
            };
            let mut localized = error.clone();
            localized.span = unit.localize(localized.span);
            let mut cross_file = Vec::new();
            localized.related.retain_mut(|related| {
                let Some(related_unit) = self
                    .units
                    .iter()
                    .find(|candidate| candidate.generated.contains(&related.span.0))
                else {
                    return false;
                };
                let span = related_unit.localize(related.span);
                if related_unit.generated == unit.generated {
                    related.span = span;
                    true
                } else {
                    cross_file.push(crate::diagnostics::ProjectRelated {
                        file: related_unit.file.clone(),
                        package: related_unit.package.clone(),
                        module: related_unit.module.clone(),
                        span,
                        message: related.message.clone(),
                    });
                    false
                }
            });
            diagnostics.push(ProjectDiagnostic {
                file: unit.file.clone(),
                source: unit.source.clone(),
                package: unit.package.clone(),
                module: unit.module.clone(),
                diagnostic: localized,
                cross_file,
            });
        }
        diagnostics
    }

    fn report(&self, errors: &[kakoi_core::Diagnostic], json: bool) {
        for diagnostic in self.localized(errors) {
            let _ = crate::diagnostics::report_project(
                &diagnostic.file,
                diagnostic.source.as_bytes(),
                std::slice::from_ref(&diagnostic.diagnostic),
                json,
                &diagnostic.package,
                &diagnostic.module,
                &diagnostic.cross_file,
            );
        }
    }
}

#[derive(Debug)]
pub(crate) struct Project {
    graph: PackageGraph,
    surface_cache: RefCell<HashMap<PathBuf, Surface>>,
}

impl Project {
    pub(crate) fn load(manifest: &Path) -> Result<Self, ProjectError> {
        let project = Self {
            graph: PackageGraph::load(manifest)?,
            surface_cache: RefCell::new(HashMap::new()),
        };
        project.validate_all_source_identities()?;
        Ok(project)
    }

    fn root_manifest(&self) -> &Manifest {
        &self.graph.packages[&self.graph.root]
    }

    fn validate_all_source_identities(&self) -> Result<(), ProjectError> {
        let mut identities = BTreeMap::new();
        for manifest in self.graph.packages.values() {
            let package_root = manifest.path.parent().expect("manifest parent");
            for source_root in [package_root.join("src"), package_root.join("tests")] {
                let metadata = match fs::symlink_metadata(&source_root) {
                    Ok(metadata) => metadata,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(ProjectError::io(&source_root, error)),
                };
                if metadata.file_type().is_symlink() || !metadata.is_dir() {
                    return Err(ProjectError::new(
                        source_root,
                        None,
                        "source roots must be regular, non-symlink directories",
                    ));
                }
                let mut pending = vec![source_root];
                while let Some(directory) = pending.pop() {
                    let mut entries = fs::read_dir(&directory)
                        .map_err(|error| ProjectError::io(&directory, error))?
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|error| ProjectError::io(&directory, error))?;
                    entries.sort_by_key(|entry| entry.file_name());
                    for entry in entries {
                        let path = entry.path();
                        let metadata = fs::symlink_metadata(&path)
                            .map_err(|error| ProjectError::io(&path, error))?;
                        if metadata.file_type().is_symlink() {
                            return Err(ProjectError::new(
                                path,
                                None,
                                "source files and directories must not be symlinks",
                            ));
                        }
                        if metadata.is_dir() {
                            pending.push(path);
                        } else if metadata.is_file()
                            && path.extension().and_then(|extension| extension.to_str())
                                == Some("koi")
                        {
                            self.validate_source_path(manifest, &path)?;
                            let snapshot = kakoi_platform::snapshot(&path)
                                .map_err(|error| ProjectError::io(&path, error))?;
                            if let Some(first) = identities.insert(snapshot.identity, path.clone())
                            {
                                if first != path {
                                    return Err(ProjectError::new(
                                        &path,
                                        None,
                                        format!(
                                            "one physical source file is used by both '{}' and '{}'",
                                            first.display(),
                                            path.display()
                                        ),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn diagnostic_context(&self, path: &Path) -> Option<(PathBuf, String, String)> {
        let normalized = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let manifest = self
            .graph
            .packages
            .values()
            .filter(|manifest| {
                normalized.starts_with(manifest.path.parent().expect("manifest parent"))
            })
            .max_by_key(|manifest| {
                manifest
                    .path
                    .parent()
                    .expect("manifest parent")
                    .components()
                    .count()
            })?;
        let root = manifest.path.parent().expect("manifest parent");
        let relative = normalized.strip_prefix(root).ok()?.to_path_buf();
        let components = relative
            .iter()
            .map(|component| component.to_str())
            .collect::<Option<Vec<_>>>()?;
        let module = match components.as_slice() {
            ["src", "lib.koi"] => String::new(),
            ["src", "main.koi"] => "main".to_owned(),
            ["src", "bin", name] => format!("bin::{}", name.strip_suffix(".koi")?),
            ["src", rest @ .., name] if name.ends_with(".koi") => rest
                .iter()
                .copied()
                .chain(std::iter::once(name.strip_suffix(".koi")?))
                .collect::<Vec<_>>()
                .join("::"),
            ["tests", rest @ .., name] if name.ends_with(".koi") => std::iter::once("tests")
                .chain(rest.iter().copied())
                .chain(std::iter::once(name.strip_suffix(".koi")?))
                .collect::<Vec<_>>()
                .join("::"),
            _ => return None,
        };
        Some((relative, manifest.package.name.clone(), module))
    }

    fn manifest_fingerprint(&self) -> Result<u64, ProjectError> {
        let mut bytes = Vec::new();
        for manifest in self.graph.packages.values() {
            bytes.extend_from_slice(manifest.package.name.as_bytes());
            bytes.extend_from_slice(
                &fs::read(&manifest.path)
                    .map_err(|error| ProjectError::io(&manifest.path, error))?,
            );
        }
        Ok(kakoi_core::sampling::trace_fingerprint(&bytes))
    }

    fn target_location(&self, target: &Target) -> Result<(PathBuf, String), ProjectError> {
        let manifest = self.root_manifest();
        let root = manifest.path.parent().expect("manifest parent");
        let (relative, module) = match target {
            Target::Main => (PathBuf::from("src/main.koi"), "main".to_owned()),
            Target::Library => (PathBuf::from("src/lib.koi"), String::new()),
            Target::Bin(name) => {
                if !package_name(name) {
                    return Err(ProjectError::new(
                        &manifest.path,
                        None,
                        format!("invalid executable target name '{name}'"),
                    ));
                }
                (
                    PathBuf::from("src/bin").join(name).with_extension("koi"),
                    format!("bin::{name}"),
                )
            }
            Target::Test(name) => (
                PathBuf::from("tests")
                    .join(name.replace("::", "/"))
                    .with_extension("koi"),
                format!("tests::{name}"),
            ),
        };
        Ok((root.join(relative), module))
    }

    fn target_surface(&self, target: &Target) -> Result<Surface, ProjectError> {
        let manifest = self.root_manifest();
        let (path, module) = self.target_location(target)?;
        self.read_surface(manifest, module, path)
    }

    pub(crate) fn compose(&self, target: Target) -> Result<CompiledProject, ProjectError> {
        self.compose_mode(target, false)
    }

    fn compose_for_check(&self, target: Target) -> Result<CompiledProject, ProjectError> {
        self.compose_mode(target, true)
    }

    fn import_findings_for_check(&self, target: &Target) -> Vec<ProjectError> {
        let root = match self.target_surface(target) {
            Ok(root) => root,
            Err(error) => return vec![error],
        };
        let root_id = root.id.clone();
        let mut surfaces = BTreeMap::from([(root_id.clone(), root)]);
        let mut completed = BTreeSet::new();
        let mut active = Vec::new();
        let mut findings = Vec::new();
        self.collect_import_findings(
            &root_id,
            &mut surfaces,
            &mut completed,
            &mut active,
            &mut findings,
        );
        findings
    }

    fn collect_import_findings(
        &self,
        id: &ModuleId,
        surfaces: &mut BTreeMap<ModuleId, Surface>,
        completed: &mut BTreeSet<ModuleId>,
        active: &mut Vec<ModuleId>,
        findings: &mut Vec<ProjectError>,
    ) {
        if let Some(start) = active.iter().position(|entry| entry == id) {
            let mut cycle = active[start..]
                .iter()
                .map(ModuleId::label)
                .collect::<Vec<_>>();
            cycle.push(id.label());
            findings.push(ProjectError::declaration(
                &surfaces[id].path,
                None,
                "DependencyCycle",
                format!("module import cycle: {}", cycle.join(" -> ")),
            ));
            return;
        }
        if completed.contains(id) {
            return;
        }
        active.push(id.clone());
        let surface = surfaces[id].clone();
        for usage in &surface.uses {
            match self.resolve_use(&surface, usage, surfaces) {
                Ok(resolved) => {
                    if let Some(start) = active
                        .iter()
                        .position(|candidate| candidate == &resolved.target)
                    {
                        let mut cycle = active[start..]
                            .iter()
                            .map(ModuleId::label)
                            .collect::<Vec<_>>();
                        cycle.push(resolved.target.label());
                        findings.push(ProjectError::declaration(
                            &surface.path,
                            Some(resolved.span.clone()),
                            "DependencyCycle",
                            format!("module import cycle: {}", cycle.join(" -> ")),
                        ));
                    } else {
                        self.collect_import_findings(
                            &resolved.target,
                            surfaces,
                            completed,
                            active,
                            findings,
                        );
                    }
                }
                Err(error) => findings.push(error),
            }
        }
        active.pop();
        completed.insert(id.clone());
    }

    fn compose_mode(
        &self,
        target: Target,
        include_tests: bool,
    ) -> Result<CompiledProject, ProjectError> {
        let root = self.target_surface(&target)?;
        if !matches!(target, Target::Library)
            && root
                .declarations
                .get("main")
                .is_some_and(|declaration| declaration.public)
        {
            return Err(ProjectError::declaration(
                &root.path,
                None,
                "InvalidEntry",
                "the executable entry must be private 'fn main()'",
            ));
        }
        let root_id = root.id.clone();
        let mut surfaces = BTreeMap::new();
        surfaces.insert(root.id.clone(), root);
        let mut records = BTreeMap::new();
        let mut active = Vec::new();
        self.visit(&root_id, &mut surfaces, &mut records, &mut active)?;
        let mut identities = BTreeMap::new();
        for record in records.values() {
            let snapshot = kakoi_platform::snapshot(&record.surface.path)
                .map_err(|error| ProjectError::io(&record.surface.path, error))?;
            if let Some(first) = identities.insert(snapshot.identity, record.surface.path.clone()) {
                return Err(ProjectError::new(
                    &record.surface.path,
                    None,
                    format!(
                        "one physical source file is used by both '{}' and '{}'",
                        first.display(),
                        record.surface.path.display()
                    ),
                ));
            }
        }

        let all_words = records
            .values()
            .flat_map(|record| {
                kakoi_core::scan(record.surface.source.as_bytes()).unwrap_or_default()
            })
            .filter(|token| token.kind == kakoi_core::Kind::Word)
            .map(|token| token.raw.to_owned())
            .collect::<BTreeSet<_>>();
        let mut serial = 0usize;
        let prefix = loop {
            let candidate = format!("__kakoi{serial}_");
            if all_words.iter().all(|word| !word.starts_with(&candidate)) {
                break candidate;
            }
            serial += 1;
        };
        let canonical = records
            .values()
            .flat_map(|record| {
                record.surface.declarations.values().map(|declaration| {
                    let package = &record.surface.id.package;
                    let components = record
                        .surface
                        .id
                        .module
                        .split("::")
                        .filter(|component| !component.is_empty())
                        .collect::<Vec<_>>();
                    let module = components.iter().fold(
                        format!("m{}", components.len()),
                        |mut encoded, component| {
                            encoded.push_str(&format!("_{}_{component}", component.len()));
                            encoded
                        },
                    );
                    (
                        (record.surface.id.clone(), declaration.name.clone()),
                        format!(
                            "{prefix}p{}_{}_{}_d{}_{}",
                            package.len(),
                            package,
                            module,
                            declaration.name.len(),
                            declaration.name,
                        ),
                    )
                })
            })
            .collect::<BTreeMap<_, _>>();

        let mut source = String::new();
        let mut units = Vec::new();
        let mut ordered = records.keys().cloned().collect::<Vec<_>>();
        ordered.sort_by_key(|id| {
            (
                usize::from(id.package != root_id.package),
                id.package.clone(),
                id.module.clone(),
            )
        });
        for id in ordered {
            let record = &records[&id];
            let keep_main = id == root_id && matches!(target, Target::Main | Target::Bin(_));
            let rewritten = self.rewrite(
                record,
                &records,
                &canonical,
                keep_main,
                include_tests && id.package == root_id.package,
            )?;
            if let Err(mut errors) = kakoi_core::validate_syntax(rewritten.source.as_bytes()) {
                let mut error = errors.remove(0);
                let local = ProjectUnit {
                    generated: 0..rewritten.source.len(),
                    file: record.surface.path.clone(),
                    package: id.package.clone(),
                    module: id.module.clone(),
                    source: record.surface.source.clone(),
                    map: rewritten.map.clone(),
                };
                error.span = local.localize(error.span);
                return Err(ProjectError::source(&record.surface.path, error));
            }
            let start = source.len();
            source.push_str(&rewritten.source);
            let end = source.len();
            source.push('\n');
            let manifest = &self.graph.packages[&record.surface.manifest];
            let file = record
                .surface
                .path
                .strip_prefix(manifest.path.parent().expect("manifest parent"))
                .unwrap_or(&record.surface.path)
                .to_path_buf();
            units.push(ProjectUnit {
                generated: start..end,
                file,
                package: id.package.clone(),
                module: id.module.clone(),
                source: record.surface.source.clone(),
                map: rewritten.map,
            });
        }
        Ok(CompiledProject { source, units })
    }

    pub(crate) fn standard_targets(&self) -> Result<Vec<Target>, ProjectError> {
        let manifest = self.root_manifest();
        let root = manifest.path.parent().expect("manifest parent");
        for reserved in [root.join("src/tests.koi"), root.join("src/tests")] {
            match fs::symlink_metadata(&reserved) {
                Ok(_) => {
                    return Err(ProjectError::new(
                        reserved,
                        None,
                        "src/tests.koi and src/tests/ are reserved for the test namespace",
                    ));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(ProjectError::io(reserved, error)),
            }
        }
        let mut targets = Vec::new();
        let has_library = root.join("src/lib.koi").exists();
        let has_main = root.join("src/main.koi").exists();
        if has_library {
            targets.push(Target::Library);
        }
        if has_main {
            targets.push(Target::Main);
        }
        let bins = root.join("src/bin");
        if bins.exists() {
            let mut names = Vec::new();
            for entry in fs::read_dir(&bins).map_err(|error| ProjectError::io(&bins, error))? {
                let entry = entry.map_err(|error| ProjectError::io(&bins, error))?;
                let path = entry.path();
                if path.extension().and_then(|value| value.to_str()) != Some("koi") {
                    continue;
                }
                let name = path
                    .file_stem()
                    .and_then(|value| value.to_str())
                    .ok_or_else(|| {
                        ProjectError::new(&path, None, "executable target name must be UTF-8")
                    })?;
                if !package_name(name) {
                    return Err(ProjectError::new(
                        &path,
                        None,
                        format!("invalid executable target name '{name}'"),
                    ));
                }
                if root.join("src/main.koi").exists() && name == manifest.package.name {
                    return Err(ProjectError::new(
                        &path,
                        None,
                        format!(
                            "binary target '{name}' conflicts with the default executable artifact"
                        ),
                    ));
                }
                names.push(name.to_owned());
            }
            names.sort();
            targets.extend(names.into_iter().map(Target::Bin));
        }
        let has_executable = targets
            .iter()
            .any(|target| matches!(target, Target::Main | Target::Bin(_)));
        if !has_main && has_executable {
            return Err(ProjectError::new(
                &manifest.path,
                None,
                "src/main.koi is required for executable projects",
            ));
        }
        if targets.is_empty() {
            return Err(ProjectError::new(
                &manifest.path,
                None,
                "project has no standard source target",
            ));
        }
        self.validate_target_identities(&targets)?;
        Ok(targets)
    }

    fn require_run_target(&self, target: &Target) -> Result<(), ProjectError> {
        let available = self.standard_targets()?;
        let present = available.iter().any(|candidate| match (candidate, target) {
            (Target::Main, Target::Main) => true,
            (Target::Bin(left), Target::Bin(right)) => left == right,
            _ => false,
        });
        if present {
            return Ok(());
        }
        let message = match target {
            Target::Main => {
                "project has no default executable target; src/main.koi is required for kakoi run"
                    .to_owned()
            }
            Target::Bin(name) => {
                format!("requested executable target '{name}' was not found at src/bin/{name}.koi")
            }
            Target::Library | Target::Test(_) => unreachable!(),
        };
        Err(ProjectError::new(&self.root_manifest().path, None, message))
    }

    fn validate_target_identities(&self, targets: &[Target]) -> Result<(), ProjectError> {
        let mut identities = BTreeMap::new();
        for target in targets {
            let (path, _) = self.target_location(target)?;
            self.validate_source_path(self.root_manifest(), &path)?;
            let snapshot =
                kakoi_platform::snapshot(&path).map_err(|error| ProjectError::io(&path, error))?;
            if let Some(first) = identities.insert(snapshot.identity, path.clone()) {
                return Err(ProjectError::new(
                    &path,
                    None,
                    format!(
                        "one physical source file is used by both '{}' and '{}'",
                        first.display(),
                        path.display()
                    ),
                ));
            }
        }
        Ok(())
    }

    fn check_targets(&self) -> Result<Vec<Target>, ProjectError> {
        let mut targets = self.standard_targets()?;
        let manifest = self.root_manifest();
        let tests = manifest
            .path
            .parent()
            .expect("manifest parent")
            .join("tests");
        if tests.exists() {
            let mut pending = vec![(tests.clone(), Vec::<String>::new())];
            let mut discovered = Vec::new();
            while let Some((directory, components)) = pending.pop() {
                let metadata = fs::symlink_metadata(&directory)
                    .map_err(|error| ProjectError::io(&directory, error))?;
                if metadata.file_type().is_symlink() || !metadata.is_dir() {
                    return Err(ProjectError::new(
                        &directory,
                        None,
                        "test source directories must be regular, non-symlink directories",
                    ));
                }
                let mut entries = fs::read_dir(&directory)
                    .map_err(|error| ProjectError::io(&directory, error))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| ProjectError::io(&directory, error))?;
                entries.sort_by_key(|entry| entry.file_name());
                for entry in entries.into_iter().rev() {
                    let path = entry.path();
                    let metadata = fs::symlink_metadata(&path)
                        .map_err(|error| ProjectError::io(&path, error))?;
                    if metadata.file_type().is_symlink() {
                        return Err(ProjectError::new(
                            &path,
                            None,
                            "test sources must not be symlinks",
                        ));
                    }
                    if metadata.is_dir() {
                        let name =
                            path.file_name()
                                .and_then(|name| name.to_str())
                                .ok_or_else(|| {
                                    ProjectError::new(
                                        &path,
                                        None,
                                        "test directory names must be UTF-8",
                                    )
                                })?;
                        if !package_name(name) {
                            return Err(ProjectError::new(
                                &path,
                                None,
                                format!("invalid test module path component '{name}'"),
                            ));
                        }
                        let mut child = components.clone();
                        child.push(name.to_owned());
                        pending.push((path, child));
                    } else if metadata.is_file()
                        && path.extension().and_then(|value| value.to_str()) == Some("koi")
                    {
                        let name =
                            path.file_stem()
                                .and_then(|name| name.to_str())
                                .ok_or_else(|| {
                                    ProjectError::new(
                                        &path,
                                        None,
                                        "test module names must be UTF-8",
                                    )
                                })?;
                        if !package_name(name) {
                            return Err(ProjectError::new(
                                &path,
                                None,
                                format!("invalid test module path component '{name}'"),
                            ));
                        }
                        let mut child = components.clone();
                        child.push(name.to_owned());
                        discovered.push(child.join("::"));
                    }
                }
            }
            discovered.sort();
            targets.extend(discovered.into_iter().map(Target::Test));
        }
        self.validate_target_identities(&targets)?;
        Ok(targets)
    }

    fn visit(
        &self,
        id: &ModuleId,
        surfaces: &mut BTreeMap<ModuleId, Surface>,
        records: &mut BTreeMap<ModuleId, ModuleRecord>,
        active: &mut Vec<ModuleId>,
    ) -> Result<(), ProjectError> {
        if let Some(start) = active.iter().position(|entry| entry == id) {
            let mut cycle = active[start..]
                .iter()
                .map(ModuleId::label)
                .collect::<Vec<_>>();
            cycle.push(id.label());
            let surface = &surfaces[id];
            return Err(ProjectError::declaration(
                &surface.path,
                None,
                "DependencyCycle",
                format!("module import cycle: {}", cycle.join(" -> ")),
            ));
        }
        if records.contains_key(id) {
            return Ok(());
        }
        active.push(id.clone());
        let surface = surfaces[id].clone();
        let mut imports = Vec::new();
        for usage in &surface.uses {
            let resolved = self.resolve_use(&surface, usage, surfaces)?;
            if let Some(start) = active
                .iter()
                .position(|candidate| candidate == &resolved.target)
            {
                let mut cycle = active[start..]
                    .iter()
                    .map(ModuleId::label)
                    .collect::<Vec<_>>();
                cycle.push(resolved.target.label());
                return Err(ProjectError::declaration(
                    &surface.path,
                    Some(resolved.span.clone()),
                    "DependencyCycle",
                    format!("module import cycle: {}", cycle.join(" -> ")),
                ));
            }
            self.visit(&resolved.target, surfaces, records, active)?;
            imports.push(resolved);
        }
        active.pop();
        records.insert(id.clone(), ModuleRecord { surface, imports });
        Ok(())
    }

    fn resolve_use(
        &self,
        from: &Surface,
        usage: &UseDecl,
        surfaces: &mut BTreeMap<ModuleId, Surface>,
    ) -> Result<ResolvedUse, ProjectError> {
        let Some(requested_package) = usage.path.first() else {
            return Err(ProjectError::declaration(
                &from.path,
                Some(usage.span.clone()),
                "UnknownName",
                "empty import path",
            ));
        };
        let from_manifest = &self.graph.packages[&from.manifest];
        let package_manifest = if requested_package == &from_manifest.package.name {
            from.manifest.clone()
        } else {
            let dependency = from_manifest
                .dependencies
                .get(requested_package)
                .ok_or_else(|| {
                    ProjectError::declaration(
                        &from.path,
                        Some(usage.span.clone()),
                        "UnknownName",
                        format!("package '{requested_package}' is not a direct dependency"),
                    )
                })?;
            from_manifest
                .path
                .parent()
                .expect("manifest parent")
                .join(&dependency.path)
                .join(MANIFEST)
                .canonicalize()
                .map_err(|error| ProjectError::io(&from_manifest.path, error))?
        };
        let manifest = &self.graph.packages[&package_manifest];
        if package_manifest != from.manifest {
            let library = manifest
                .path
                .parent()
                .expect("manifest parent")
                .join("src/lib.koi");
            if !self.source_exists(manifest, &library)? {
                return Err(ProjectError::declaration(
                    &from.path,
                    Some(usage.span.clone()),
                    "UnknownName",
                    format!(
                        "dependency package '{}' has no src/lib.koi library root",
                        manifest.package.name
                    ),
                ));
            }
        }
        let tail = &usage.path[1..];
        if tail.is_empty() {
            return Err(ProjectError::declaration(
                &from.path,
                Some(usage.span.clone()),
                "UnknownName",
                "an import must name a module or declaration",
            ));
        }
        if matches!(tail.first().map(String::as_str), Some("main" | "bin")) {
            return Err(ProjectError::declaration(
                &from.path,
                Some(usage.span.clone()),
                "UnknownName",
                "executable roots under src/main.koi and src/bin/ are not importable modules",
            ));
        }
        if tail.first().is_some_and(|component| component == "tests")
            && (manifest.package.name != from_manifest.package.name
                || !from.id.module.starts_with("tests::"))
        {
            return Err(ProjectError::declaration(
                &from.path,
                Some(usage.span.clone()),
                "UnknownName",
                "the test namespace is available only to tests in the same root package",
            ));
        }

        let module_candidate = tail.join("::");
        let module_path = if tail.iter().all(|component| package_name(component)) {
            Some(self.module_path(manifest, tail)?)
        } else {
            None
        };
        let module_exists = match &module_path {
            Some(path) => self.source_exists(manifest, path)?,
            None => false,
        };
        let (symbol_module, symbol_name) = tail.split_at(tail.len() - 1);
        let symbol_path = self.module_path(manifest, symbol_module)?;
        let symbol_module_exists = self.source_exists(manifest, &symbol_path)?;
        let symbol_id = ModuleId {
            package: manifest.package.name.clone(),
            module: symbol_module.join("::"),
        };
        if symbol_module_exists && !surfaces.contains_key(&symbol_id) {
            let loaded =
                self.read_surface(manifest, symbol_id.module.clone(), symbol_path.clone())?;
            surfaces.insert(symbol_id.clone(), loaded);
        }
        let symbol_exists = symbol_module_exists
            && surfaces[&symbol_id]
                .declarations
                .contains_key(&symbol_name[0]);
        if module_exists && symbol_exists {
            return Err(ProjectError::declaration(
                &from.path,
                Some(usage.span.clone()),
                "DuplicateBinding",
                format!(
                    "ambiguous import '{}': both a module and declaration path exist",
                    usage.path.join("::")
                ),
            ));
        }
        let (module, path, symbol) = if module_exists {
            (
                module_candidate,
                module_path.expect("existing module path"),
                None,
            )
        } else if symbol_exists {
            (
                symbol_module.join("::"),
                symbol_path,
                Some(symbol_name[0].clone()),
            )
        } else {
            return Err(ProjectError::declaration(
                &from.path,
                Some(usage.span.clone()),
                "UnknownName",
                format!("unresolved import '{}'", usage.path.join("::")),
            ));
        };
        let id = ModuleId {
            package: manifest.package.name.clone(),
            module,
        };
        if !surfaces.contains_key(&id) {
            let loaded = self.read_surface(manifest, id.module.clone(), path)?;
            surfaces.insert(id.clone(), loaded);
        }
        if let Some(name) = &symbol {
            let declaration = surfaces[&id].declarations.get(name).ok_or_else(|| {
                ProjectError::declaration(
                    &from.path,
                    Some(usage.span.clone()),
                    "UnknownName",
                    format!("module '{}' does not export '{name}'", id.label()),
                )
            })?;
            if !declaration.public {
                return Err(ProjectError::declaration(
                    &from.path,
                    Some(usage.span.clone()),
                    "UnknownName",
                    format!("cannot import private declaration '{}::{name}'", id.label()),
                ));
            }
        }
        let binding = usage.alias.clone().unwrap_or_else(|| {
            symbol
                .clone()
                .unwrap_or_else(|| tail.last().expect("nonempty import").clone())
        });
        Ok(ResolvedUse {
            binding,
            target: id,
            symbol,
            span: usage.span.clone(),
        })
    }

    fn module_path(
        &self,
        manifest: &Manifest,
        components: &[String],
    ) -> Result<PathBuf, ProjectError> {
        for component in components {
            if !package_name(component) {
                return Err(ProjectError::new(
                    &manifest.path,
                    None,
                    format!(
                        "module path component '{component}' must use lowercase package-name syntax"
                    ),
                ));
            }
        }
        let project = manifest.path.parent().expect("manifest parent");
        let (root, components) = if components.first().is_some_and(|part| part == "tests") {
            (project.join("tests"), &components[1..])
        } else {
            (project.join("src"), components)
        };
        if components.is_empty() {
            Ok(root.join("lib.koi"))
        } else {
            let mut path = root;
            for component in &components[..components.len() - 1] {
                path.push(component);
            }
            path.push(format!("{}.koi", components.last().expect("nonempty")));
            Ok(path)
        }
    }

    fn source_exists(&self, manifest: &Manifest, path: &Path) -> Result<bool, ProjectError> {
        match fs::symlink_metadata(path) {
            Ok(_) => {
                self.validate_source_path(manifest, path)?;
                Ok(true)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(ProjectError::io(path, error)),
        }
    }

    fn validate_source_path(&self, manifest: &Manifest, path: &Path) -> Result<(), ProjectError> {
        let project_root = manifest.path.parent().expect("manifest parent");
        let relative = path
            .strip_prefix(project_root)
            .map_err(|_| ProjectError::new(path, None, "source path escaped its package root"))?;
        let components = relative.components().collect::<Vec<_>>();
        for (index, component) in components.iter().enumerate().skip(1) {
            let value = if index + 1 == components.len() {
                Path::new(component.as_os_str())
                    .file_stem()
                    .and_then(|stem| stem.to_str())
            } else {
                component.as_os_str().to_str()
            };
            if value.is_none_or(|value| !package_name(value)) {
                return Err(ProjectError::new(
                    path,
                    None,
                    format!(
                        "source path component '{}' must use lowercase package-name syntax",
                        component.as_os_str().to_string_lossy()
                    ),
                ));
            }
        }
        let mut current = project_root.to_path_buf();
        for component in relative.components() {
            let requested = component.as_os_str();
            let exact = fs::read_dir(&current)
                .map_err(|error| ProjectError::io(&current, error))?
                .filter_map(Result::ok)
                .any(|entry| entry.file_name() == requested);
            if !exact {
                return Err(ProjectError::new(
                    path,
                    None,
                    format!(
                        "source path component '{}' does not match its directory entry exactly",
                        requested.to_string_lossy()
                    ),
                ));
            }
            current.push(component);
            let metadata = fs::symlink_metadata(&current)
                .map_err(|error| ProjectError::io(&current, error))?;
            if metadata.file_type().is_symlink() {
                return Err(ProjectError::new(
                    &current,
                    None,
                    "source files and directories must not be symlinks",
                ));
            }
        }
        if !fs::metadata(path)
            .map_err(|error| ProjectError::io(path, error))?
            .is_file()
        {
            return Err(ProjectError::new(
                path,
                None,
                "expected a regular source file",
            ));
        }
        Ok(())
    }

    fn read_surface(
        &self,
        manifest: &Manifest,
        module: String,
        path: PathBuf,
    ) -> Result<Surface, ProjectError> {
        self.validate_source_path(manifest, &path)?;
        let source = fs::read_to_string(&path).map_err(|error| ProjectError::io(&path, error))?;
        if let Some(surface) = self.surface_cache.borrow().get(&path) {
            if surface.source == source {
                return Ok(surface.clone());
            }
        }
        let tokens = kakoi_core::scan(source.as_bytes())
            .map_err(|error| ProjectError::source(&path, error))?;
        let tokens = tokens
            .iter()
            .filter(|token| !matches!(token.kind, kakoi_core::Kind::Trivia | kakoi_core::Kind::End))
            .collect::<Vec<_>>();
        let mut uses = Vec::new();
        let mut declarations = BTreeMap::new();
        let mut public_spans = Vec::new();
        let mut test_spans = Vec::new();
        let mut member_spans = Vec::new();
        let mut depth = 0usize;
        let mut seen_declaration = false;
        let mut declaration_start = true;
        let mut braced_declaration = false;
        let mut index = 0usize;
        while index < tokens.len() {
            let token = tokens[index];
            if depth == 0
                && declaration_start
                && token.raw == "test"
                && tokens.get(index + 1).is_some_and(|next| next.raw == "fn")
            {
                seen_declaration = true;
                let Some(name) = tokens
                    .get(index + 2)
                    .filter(|token| token.kind == kakoi_core::Kind::Word)
                else {
                    return Err(ProjectError::syntax(
                        &path,
                        Some(token.span.0..token.span.1),
                        "expected a test function name",
                    ));
                };
                declarations
                    .entry(name.raw.to_owned())
                    .or_insert(Declaration {
                        name: name.raw.to_owned(),
                        public: false,
                        private_fields: None,
                        parameter_types: Vec::new(),
                        result_type: None,
                        alias_type: None,
                    });
                let Some(open) =
                    (index + 2..tokens.len()).find(|&cursor| tokens[cursor].raw == "{")
                else {
                    return Err(ProjectError::syntax(
                        &path,
                        Some(token.span.0..token.span.1),
                        "expected a body after test fn",
                    ));
                };
                let mut nesting = 1usize;
                let mut cursor = open + 1;
                while cursor < tokens.len() && nesting > 0 {
                    match tokens[cursor].raw {
                        "{" => nesting += 1,
                        "}" => nesting -= 1,
                        _ => {}
                    }
                    cursor += 1;
                }
                if nesting != 0 {
                    return Err(ProjectError::syntax(
                        &path,
                        Some(token.span.0..source.len()),
                        "unterminated test fn body",
                    ));
                }
                test_spans.push(token.span.0..tokens[cursor - 1].span.1);
                index = cursor;
                declaration_start = true;
                continue;
            }
            if depth == 0 && declaration_start && token.raw == "use" {
                if seen_declaration {
                    return Err(ProjectError::syntax(
                        &path,
                        Some(token.span.0..token.span.1),
                        "use declarations must precede ordinary declarations",
                    ));
                }
                let start = token.span.0;
                index += 1;
                let mut import_path = Vec::new();
                loop {
                    let Some(part) = tokens.get(index) else {
                        return Err(ProjectError::syntax(
                            &path,
                            Some(start..source.len()),
                            "unterminated use declaration",
                        ));
                    };
                    if part.kind != kakoi_core::Kind::Word {
                        return Err(ProjectError::syntax(
                            &path,
                            Some(part.span.0..part.span.1),
                            "expected an import path component",
                        ));
                    }
                    import_path.push(part.raw.to_owned());
                    index += 1;
                    if tokens.get(index).is_some_and(|next| next.raw == "::") {
                        index += 1;
                        continue;
                    }
                    break;
                }
                let alias = if tokens.get(index).is_some_and(|next| next.raw == "as") {
                    index += 1;
                    let Some(alias) = tokens
                        .get(index)
                        .filter(|token| token.kind == kakoi_core::Kind::Word)
                    else {
                        return Err(ProjectError::syntax(
                            &path,
                            Some(start..source.len()),
                            "expected an alias after 'as'",
                        ));
                    };
                    index += 1;
                    Some(alias.raw.to_owned())
                } else {
                    None
                };
                let Some(end) = tokens.get(index).filter(|token| token.raw == ";") else {
                    return Err(ProjectError::syntax(
                        &path,
                        Some(start..source.len()),
                        "expected ';' after use declaration",
                    ));
                };
                uses.push(UseDecl {
                    path: import_path,
                    alias,
                    span: start..end.span.1,
                });
                index += 1;
                declaration_start = true;
                continue;
            }
            if depth == 0 && declaration_start {
                let (public, keyword_index) = if token.raw == "pub" {
                    public_spans.push(token.span.0..token.span.1);
                    (true, index + 1)
                } else {
                    (false, index)
                };
                if let Some(keyword) = tokens.get(keyword_index) {
                    if matches!(keyword.raw, "type" | "family" | "fn") {
                        seen_declaration = true;
                        declaration_start = false;
                        braced_declaration = keyword.raw == "fn";
                        let Some(name) = tokens
                            .get(keyword_index + 1)
                            .filter(|name| name.kind == kakoi_core::Kind::Word)
                        else {
                            return Err(ProjectError::syntax(
                                &path,
                                Some(keyword.span.0..keyword.span.1),
                                "expected declaration name",
                            ));
                        };
                        declarations
                            .entry(name.raw.to_owned())
                            .or_insert(Declaration {
                                name: name.raw.to_owned(),
                                public,
                                private_fields: None,
                                parameter_types: Vec::new(),
                                result_type: None,
                                alias_type: None,
                            });
                    } else if public {
                        return Err(ProjectError::syntax(
                            &path,
                            Some(token.span.0..token.span.1),
                            "expected a declaration after 'pub'",
                        ));
                    }
                }
            }
            match token.raw {
                "{" | "(" | "[" => depth += 1,
                "}" | ")" | "]" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && token.raw == "}" && braced_declaration {
                        declaration_start = true;
                        braced_declaration = false;
                    }
                }
                ";" if depth == 0 && !braced_declaration => declaration_start = true,
                _ => {}
            }
            index += 1;
        }
        for index in 0..tokens.len().saturating_sub(4) {
            let keyword = index + usize::from(tokens[index].raw == "pub");
            if tokens.get(keyword).is_none_or(|token| token.raw != "fn") {
                continue;
            }
            let Some(name) = tokens.get(keyword + 1) else {
                continue;
            };
            if tokens.get(keyword + 2).is_none_or(|token| token.raw != "(") {
                continue;
            }
            let mut parameter_types = Vec::new();
            let mut depth = 1usize;
            let mut cursor = keyword + 3;
            while cursor < tokens.len() && depth > 0 {
                match tokens[cursor].raw {
                    "(" => depth += 1,
                    ")" => depth -= 1,
                    ":" if depth == 1 => {
                        if let Some(parameter_type) = tokens
                            .get(cursor + 1)
                            .filter(|token| token.kind == kakoi_core::Kind::Word)
                        {
                            parameter_types.push(
                                type_reference(&tokens, cursor + 1)
                                    .unwrap_or_else(|| vec![parameter_type.raw.to_owned()]),
                            );
                        }
                    }
                    _ => {}
                }
                cursor += 1;
            }
            let result_type = if tokens.get(cursor).is_some_and(|token| token.raw == "->") {
                type_reference(&tokens, cursor + 1)
            } else {
                None
            };
            if let Some(declaration) = declarations.get_mut(name.raw) {
                declaration.parameter_types = parameter_types;
                declaration.result_type = result_type;
            }
        }
        for index in 0..tokens.len().saturating_sub(5) {
            let keyword = if tokens[index].raw == "pub" {
                index + 1
            } else {
                index
            };
            if tokens.get(keyword).is_none_or(|token| token.raw != "type")
                || tokens
                    .get(keyword + 2)
                    .is_none_or(|token| token.raw != "is")
                || tokens
                    .get(keyword + 3)
                    .is_none_or(|token| token.raw != "struct")
                || tokens.get(keyword + 4).is_none_or(|token| token.raw != "{")
            {
                continue;
            }
            let name = tokens[keyword + 1].raw;
            let mut private_fields = BTreeSet::new();
            let mut cursor = keyword + 5;
            let mut nesting = 1usize;
            while cursor < tokens.len() && nesting > 0 {
                if nesting == 1 && (cursor == keyword + 5 || tokens[cursor - 1].raw == ";") {
                    let public = tokens[cursor].raw == "pub";
                    let field_index = cursor + usize::from(public);
                    if tokens
                        .get(field_index)
                        .is_some_and(|token| token.kind == kakoi_core::Kind::Word)
                        && tokens
                            .get(field_index + 1)
                            .is_some_and(|token| token.raw == ":")
                    {
                        member_spans.push(tokens[field_index].span.0..tokens[field_index].span.1);
                        if !public {
                            private_fields.insert(tokens[field_index].raw.to_owned());
                        }
                    }
                }
                match tokens[cursor].raw {
                    "{" | "(" | "[" => nesting += 1,
                    "}" | ")" | "]" => nesting = nesting.saturating_sub(1),
                    _ => {}
                }
                cursor += 1;
            }
            if let Some(declaration) = declarations.get_mut(name) {
                declaration.private_fields = Some(private_fields);
            }
        }
        for index in 0..tokens.len().saturating_sub(4) {
            let keyword = index + usize::from(tokens[index].raw == "pub");
            if tokens.get(keyword).is_none_or(|token| token.raw != "type")
                || tokens
                    .get(keyword + 2)
                    .is_none_or(|token| token.raw != "is")
            {
                continue;
            }
            let alias = tokens[keyword + 1].raw;
            let base = tokens[keyword + 3];
            if base.kind == kakoi_core::Kind::Word && !matches!(base.raw, "struct" | "enum") {
                if let Some(declaration) = declarations.get_mut(alias) {
                    declaration.alias_type = type_reference(&tokens, keyword + 3);
                }
            }
        }
        for _ in 0..declarations.len() {
            let mut changed = false;
            for index in 0..tokens.len().saturating_sub(4) {
                let keyword = index + usize::from(tokens[index].raw == "pub");
                if tokens.get(keyword).is_none_or(|token| token.raw != "type")
                    || tokens
                        .get(keyword + 2)
                        .is_none_or(|token| token.raw != "is")
                {
                    continue;
                }
                let alias = tokens[keyword + 1].raw;
                let base = tokens[keyword + 3].raw;
                let inherited = declarations
                    .get(base)
                    .and_then(|declaration| declaration.private_fields.clone());
                if let Some(fields) = inherited {
                    if let Some(declaration) = declarations.get_mut(alias) {
                        if declaration.private_fields.is_none() {
                            declaration.private_fields = Some(fields);
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
        for index in 0..tokens.len().saturating_sub(5) {
            let keyword = index + usize::from(tokens[index].raw == "pub");
            if tokens.get(keyword).is_none_or(|token| token.raw != "type")
                || tokens
                    .get(keyword + 2)
                    .is_none_or(|token| token.raw != "is")
                || tokens
                    .get(keyword + 3)
                    .is_none_or(|token| token.raw != "enum")
                || tokens.get(keyword + 4).is_none_or(|token| token.raw != "{")
            {
                continue;
            }
            let mut cursor = keyword + 5;
            let mut expect_variant = true;
            while cursor < tokens.len() && tokens[cursor].raw != "}" {
                if expect_variant && tokens[cursor].kind == kakoi_core::Kind::Word {
                    member_spans.push(tokens[cursor].span.0..tokens[cursor].span.1);
                    expect_variant = false;
                } else if tokens[cursor].raw == "," {
                    expect_variant = true;
                }
                cursor += 1;
            }
        }
        let private_types = declarations
            .values()
            .filter(|declaration| !declaration.public)
            .map(|declaration| declaration.name.as_str())
            .collect::<BTreeSet<_>>();
        for index in 0..tokens.len().saturating_sub(2) {
            if tokens[index].raw != "pub" {
                continue;
            }
            let kind = tokens[index + 1].raw;
            if !matches!(kind, "fn" | "type" | "family") {
                continue;
            }
            let mut cursor = index + 3;
            let mut nesting = 0usize;
            let mut public_field = false;
            let mut struct_type = false;
            while cursor < tokens.len() {
                let token = tokens[cursor];
                if kind == "fn" && nesting == 0 && token.raw == "{" {
                    break;
                }
                if kind != "fn" && nesting == 0 && token.raw == ";" {
                    break;
                }
                if kind == "type" && token.raw == "struct" {
                    struct_type = true;
                }
                if struct_type && nesting == 1 && token.raw == "pub" {
                    public_field = true;
                    cursor += 1;
                    continue;
                }
                let externally_visible = !struct_type || public_field || kind == "fn";
                if externally_visible && private_types.contains(token.raw) {
                    return Err(ProjectError::declaration(
                        &path,
                        Some(token.span.0..token.span.1),
                        "InvalidDeclaration",
                        format!("public API exposes private type '{}'", token.raw),
                    ));
                }
                match token.raw {
                    "{" | "(" | "[" => nesting += 1,
                    "}" | ")" | "]" => nesting = nesting.saturating_sub(1),
                    ";" if struct_type && nesting == 1 => public_field = false,
                    _ => {}
                }
                cursor += 1;
            }
        }
        let id = ModuleId {
            package: manifest.package.name.clone(),
            module,
        };
        let surface = Surface {
            id,
            manifest: manifest.path.clone(),
            path: path.clone(),
            source,
            uses,
            declarations,
            public_spans,
            test_spans,
            member_spans,
        };
        self.surface_cache
            .borrow_mut()
            .insert(path, surface.clone());
        Ok(surface)
    }

    fn rewrite(
        &self,
        record: &ModuleRecord,
        records: &BTreeMap<ModuleId, ModuleRecord>,
        canonical: &BTreeMap<(ModuleId, String), String>,
        keep_main: bool,
        include_tests: bool,
    ) -> Result<RewrittenSource, ProjectError> {
        let surface = &record.surface;
        if !keep_main && surface.declarations.contains_key("main") {
            return Err(ProjectError::declaration(
                &surface.path,
                None,
                "InvalidEntry",
                "fn main() is allowed only in an executable root",
            ));
        }
        let mut names = surface
            .declarations
            .keys()
            .map(|name| {
                let replacement = if keep_main && name == "main" {
                    "main".to_owned()
                } else {
                    canonical[&(surface.id.clone(), name.clone())].clone()
                };
                (name.clone(), replacement)
            })
            .collect::<BTreeMap<_, _>>();
        let mut module_aliases = BTreeMap::new();
        let mut bindings = surface
            .declarations
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>();
        let mut external_structs = BTreeMap::<String, (BTreeSet<String>, String)>::new();
        let mut external_functions = BTreeMap::<
            String,
            (
                Vec<Option<(BTreeSet<String>, String)>>,
                Option<(BTreeSet<String>, String)>,
            ),
        >::new();
        for import in &record.imports {
            if !bindings.insert(import.binding.clone()) {
                return Err(ProjectError::declaration(
                    &surface.path,
                    Some(import.span.clone()),
                    "DuplicateBinding",
                    format!("import '{}' conflicts with another binding", import.binding),
                ));
            }
            if let Some(symbol) = &import.symbol {
                names.insert(
                    import.binding.clone(),
                    canonical[&(import.target.clone(), symbol.clone())].clone(),
                );
                if let Some(identity) =
                    private_struct_identity(&records[&import.target], records, symbol)
                {
                    external_structs.insert(import.binding.clone(), identity);
                }
                if let Some(declaration) = records
                    .get(&import.target)
                    .and_then(|target| target.surface.declarations.get(symbol))
                    .filter(|declaration| {
                        !declaration.parameter_types.is_empty() || declaration.result_type.is_some()
                    })
                {
                    let target = &records[&import.target];
                    let private_type =
                        |path: &[String]| private_struct_reference(target, records, path);
                    external_functions.insert(
                        import.binding.clone(),
                        (
                            declaration
                                .parameter_types
                                .iter()
                                .map(|path| private_type(path))
                                .collect(),
                            declaration.result_type.as_deref().and_then(private_type),
                        ),
                    );
                }
            } else {
                module_aliases.insert(import.binding.clone(), import.target.clone());
            }
        }
        let tokens = kakoi_core::scan(surface.source.as_bytes())
            .map_err(|error| ProjectError::source(&surface.path, error))?;
        let tokens = tokens
            .iter()
            .filter(|token| !matches!(token.kind, kakoi_core::Kind::Trivia | kakoi_core::Kind::End))
            .collect::<Vec<_>>();
        let mut visible_private_structs = external_structs
            .iter()
            .map(|(name, identity)| (name.clone(), identity.clone()))
            .collect::<BTreeMap<_, _>>();
        for _ in 0..surface.declarations.len() {
            let mut changed = false;
            for index in 0..tokens.len().saturating_sub(4) {
                let keyword = index + usize::from(tokens[index].raw == "pub");
                if tokens.get(keyword).is_none_or(|token| token.raw != "type")
                    || tokens
                        .get(keyword + 2)
                        .is_none_or(|token| token.raw != "is")
                {
                    continue;
                }
                let alias = tokens[keyword + 1].raw;
                if visible_private_structs.contains_key(alias) {
                    continue;
                }
                let base = tokens[keyword + 3].raw;
                let direct = visible_private_structs.get(base).cloned();
                let qualified = module_aliases
                    .get(base)
                    .filter(|_| {
                        tokens
                            .get(keyword + 4)
                            .is_some_and(|token| token.raw == "::")
                    })
                    .and_then(|target| {
                        let name = tokens.get(keyword + 5)?.raw;
                        private_struct_identity(records.get(target)?, records, name)
                    });
                if let Some(identity) = direct.or(qualified) {
                    visible_private_structs.insert(alias.to_owned(), identity);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        for declaration in surface.declarations.values().filter(|declaration| {
            !declaration.parameter_types.is_empty() || declaration.result_type.is_some()
        }) {
            let private_type = |path: &[String]| match path {
                [name] => visible_private_structs.get(name).cloned(),
                [module, name] => module_aliases
                    .get(module)
                    .and_then(|target| records.get(target))
                    .and_then(|target| private_struct_identity(target, records, name)),
                _ => None,
            };
            external_functions.insert(
                declaration.name.clone(),
                (
                    declaration
                        .parameter_types
                        .iter()
                        .map(|path| private_type(path))
                        .collect(),
                    declaration.result_type.as_deref().and_then(private_type),
                ),
            );
        }
        let local_ranges = local_value_ranges(&tokens);
        let mut removed = surface
            .uses
            .iter()
            .map(|usage| usage.span.clone())
            .collect::<Vec<_>>();
        if !include_tests {
            removed.extend(surface.test_spans.iter().cloned());
        }
        let mut typed_values =
            Vec::<(String, Range<usize>, Range<usize>, BTreeSet<String>, String)>::new();
        for index in 1..tokens.len().saturating_sub(1) {
            if tokens[index].raw != ":" {
                continue;
            }
            let direct = visible_private_structs
                .get(tokens[index + 1].raw)
                .map(|(fields, owner)| (fields.clone(), owner.clone(), index + 2));
            let qualified = module_aliases
                .get(tokens[index + 1].raw)
                .filter(|_| tokens.get(index + 2).is_some_and(|token| token.raw == "::"))
                .and_then(|target| {
                    let name = tokens.get(index + 3)?.raw;
                    private_struct_identity(records.get(target)?, records, name)
                        .map(|(fields, owner)| (fields, owner, index + 4))
                });
            let Some((fields, owner, after_type)) = direct.or(qualified) else {
                continue;
            };
            if tokens[index - 1].kind == kakoi_core::Kind::Word {
                let binding = tokens[index - 1];
                if let Some(scope) = local_ranges.get(binding.raw).and_then(|ranges| {
                    ranges
                        .iter()
                        .find(|range| range.declaration.start == binding.span.0)
                }) {
                    typed_values.push((
                        binding.raw.to_owned(),
                        scope.declaration.clone(),
                        scope.scope.clone(),
                        fields.clone(),
                        owner.clone(),
                    ));
                }
            }
            if !fields.is_empty()
                && tokens.get(after_type).is_some_and(|token| token.raw == "=")
                && tokens
                    .get(after_type + 1)
                    .is_some_and(|token| token.raw == "{")
            {
                return Err(ProjectError::operation(
                    &surface.path,
                    Some(tokens[index + 1].span.0..tokens[after_type - 1].span.1),
                    format!(
                        "cannot construct an imported struct with private fields from '{owner}'"
                    ),
                ));
            }
        }
        for index in 0..tokens.len() {
            let direct = external_functions
                .get(tokens[index].raw)
                .filter(|_| tokens.get(index + 1).is_some_and(|token| token.raw == "("))
                .map(|(parameters, result)| (parameters.clone(), result.clone(), index + 1));
            let qualified = module_aliases
                .get(tokens[index].raw)
                .filter(|_| tokens.get(index + 1).is_some_and(|token| token.raw == "::"))
                .and_then(|target| {
                    let name = tokens.get(index + 2)?.raw;
                    if tokens.get(index + 3)?.raw != "(" {
                        return None;
                    }
                    let target_record = records.get(target)?;
                    let declaration = target_record
                        .surface
                        .declarations
                        .get(name)
                        .filter(|declaration| declaration.public)?;
                    let private_type =
                        |path: &[String]| private_struct_reference(target_record, records, path);
                    Some((
                        declaration
                            .parameter_types
                            .iter()
                            .map(|path| private_type(path))
                            .collect::<Vec<_>>(),
                        declaration.result_type.as_deref().and_then(private_type),
                        index + 3,
                    ))
                });
            let Some((parameters, result, open)) = direct.or(qualified) else {
                continue;
            };
            let mut parameter = 0usize;
            let mut parens = 1usize;
            let mut braces = 0usize;
            let mut brackets = 0usize;
            let mut argument_start = true;
            let mut cursor = open + 1;
            while cursor < tokens.len() && parens > 0 {
                let token = tokens[cursor];
                if argument_start && token.raw == "{" {
                    if let Some(Some((fields, owner))) = parameters.get(parameter) {
                        let field = fields.iter().next().expect("private field set is nonempty");
                        return Err(ProjectError::operation(
                            &surface.path,
                            Some(token.span.0..token.span.1),
                            format!(
                                "cannot construct an imported struct with private field '{field}' from '{owner}'"
                            ),
                        ));
                    }
                    argument_start = false;
                } else if !matches!(token.raw, "(" | "," | ")") {
                    argument_start = false;
                }
                match token.raw {
                    "(" => parens += 1,
                    ")" => parens -= 1,
                    "{" => braces += 1,
                    "}" => braces = braces.saturating_sub(1),
                    "[" => brackets += 1,
                    "]" => brackets = brackets.saturating_sub(1),
                    "," if parens == 1 && braces == 0 && brackets == 0 => {
                        parameter += 1;
                        argument_start = true;
                    }
                    _ => {}
                }
                cursor += 1;
            }
            let mut expression_start = index;
            while expression_start > 0
                && tokens[expression_start - 1].raw == "("
                && grouping_parenthesis(&tokens, expression_start - 1)
                && tokens.get(cursor).is_some_and(|token| token.raw == ")")
            {
                expression_start -= 1;
                cursor += 1;
            }
            if let Some((fields, owner)) = result {
                if tokens.get(cursor).is_some_and(|token| token.raw == ".") {
                    if let Some(field) = tokens.get(cursor + 1) {
                        if fields.contains(field.raw) {
                            return Err(ProjectError::operation(
                                &surface.path,
                                Some(field.span.0..field.span.1),
                                format!(
                                    "private field '{}' belongs to module '{owner}'",
                                    field.raw
                                ),
                            ));
                        }
                    }
                }
            }
        }
        for dot in 0..tokens.len() {
            if tokens[dot].raw != "." {
                continue;
            }
            let Some(base) = wrapped_word_before(&tokens, dot) else {
                continue;
            };
            let Some(field) = tokens.get(dot + 1) else {
                continue;
            };
            let Some(binding) = local_ranges.get(tokens[base].raw).and_then(|ranges| {
                ranges
                    .iter()
                    .filter(|range| range.scope.contains(&tokens[base].span.0))
                    .max_by_key(|range| range.scope.start)
            }) else {
                continue;
            };
            let Some((_, _, _, fields, owner)) =
                typed_values.iter().find(|(name, declaration, _, _, _)| {
                    name == tokens[base].raw && declaration == &binding.declaration
                })
            else {
                continue;
            };
            if fields.contains(field.raw) {
                return Err(ProjectError::operation(
                    &surface.path,
                    Some(field.span.0..field.span.1),
                    format!("private field '{}' belongs to module '{owner}'", field.raw),
                ));
            }
        }
        let mut edits = removed
            .iter()
            .cloned()
            .chain(surface.public_spans.iter().cloned())
            .map(|span| (span, String::new()))
            .collect::<Vec<_>>();
        let mut index = 0usize;
        while index < tokens.len() {
            let token = tokens[index];
            if removed.iter().any(|span| span.contains(&token.span.0)) {
                index += 1;
                continue;
            }
            if token.kind == kakoi_core::Kind::Word
                && tokens.get(index + 1).is_some_and(|next| next.raw == "::")
            {
                if let Some(declaration) = names.get(token.raw) {
                    edits.push((token.span.0..token.span.1, declaration.clone()));
                    index += 1;
                    continue;
                }
                if primitive_type(token.raw) {
                    index += 1;
                    continue;
                }
                let Some(member) = tokens
                    .get(index + 2)
                    .filter(|next| next.kind == kakoi_core::Kind::Word)
                else {
                    return Err(ProjectError::syntax(
                        &surface.path,
                        Some(token.span.0..token.span.1),
                        "expected a declaration after '::'",
                    ));
                };
                let target = module_aliases.get(token.raw).ok_or_else(|| {
                    ProjectError::declaration(
                        &surface.path,
                        Some(token.span.0..member.span.1),
                        "UnknownName",
                        "cross-file qualified access requires an explicit module use",
                    )
                })?;
                let exported = records
                    .get(target)
                    .and_then(|record| record.surface.declarations.get(member.raw))
                    .filter(|declaration| declaration.public)
                    .ok_or_else(|| {
                        ProjectError::declaration(
                            &surface.path,
                            Some(member.span.0..member.span.1),
                            "UnknownName",
                            format!(
                                "module '{}' does not export '{}'",
                                target.label(),
                                member.raw
                            ),
                        )
                    })?;
                let declaration = &canonical[&(target.clone(), exported.name.clone())];
                edits.push((token.span.0..member.span.1, declaration.clone()));
                index += 3;
                continue;
            }
            if token.kind == kakoi_core::Kind::Word {
                let in_test = include_tests
                    && surface
                        .test_spans
                        .iter()
                        .any(|span| span.contains(&token.span.0));
                let contextual_test = in_test
                    && token.raw == "test"
                    && tokens.get(index + 1).is_some_and(|next| next.raw == "fn");
                let test_builtin = in_test
                    && matches!(token.raw, "assert" | "assert_eq")
                    && tokens.get(index + 1).is_some_and(|next| next.raw == "(");
                let member = surface
                    .member_spans
                    .iter()
                    .any(|span| span.contains(&token.span.0))
                    || tokens
                        .get(index.wrapping_sub(1))
                        .is_some_and(|prior| matches!(prior.raw, "." | "::"))
                    || tokens.get(index + 1).is_some_and(|next| next.raw == ":");
                let local = local_ranges.get(token.raw).is_some_and(|ranges| {
                    ranges
                        .iter()
                        .any(|range| range.scope.contains(&token.span.0))
                });
                let local_declaration = tokens
                    .get(index.wrapping_sub(1))
                    .is_some_and(|prior| prior.raw == "let")
                    || (tokens
                        .get(index.wrapping_sub(1))
                        .is_some_and(|prior| prior.raw == "mut")
                        && tokens
                            .get(index.wrapping_sub(2))
                            .is_some_and(|prior| prior.raw == "let"))
                    || (tokens
                        .get(index.wrapping_sub(1))
                        .is_some_and(|prior| prior.raw == "(")
                        && tokens
                            .get(index.wrapping_sub(2))
                            .is_some_and(|prior| prior.raw == "for"));
                if !contextual_test && !test_builtin && !member && !local && !local_declaration {
                    if let Some(replacement) = names.get(token.raw) {
                        edits.push((token.span.0..token.span.1, replacement.clone()));
                    }
                }
            }
            index += 1;
        }
        edits.sort_by_key(|(span, _)| (span.start, span.end));
        let mut output = String::new();
        let mut map = Vec::new();
        let mut cursor = 0usize;
        for (span, replacement) in edits {
            if span.start < cursor {
                continue;
            }
            let unchanged_start = output.len();
            output.push_str(&surface.source[cursor..span.start]);
            let unchanged_end = output.len();
            if unchanged_start != unchanged_end {
                map.push(SourceMapSegment {
                    generated: unchanged_start..unchanged_end,
                    original: cursor..span.start,
                });
            }
            let replacement_start = output.len();
            output.push_str(&replacement);
            let replacement_end = output.len();
            if replacement_start != replacement_end {
                map.push(SourceMapSegment {
                    generated: replacement_start..replacement_end,
                    original: span.clone(),
                });
            }
            cursor = span.end;
        }
        let unchanged_start = output.len();
        output.push_str(&surface.source[cursor..]);
        let unchanged_end = output.len();
        if unchanged_start != unchanged_end {
            map.push(SourceMapSegment {
                generated: unchanged_start..unchanged_end,
                original: cursor..surface.source.len(),
            });
        }
        Ok(RewrittenSource {
            source: output,
            map,
        })
    }
}

impl Target {
    #[cfg(test)]
    pub(crate) fn name(&self) -> String {
        match self {
            Self::Library => "library".to_owned(),
            Self::Main => "app".to_owned(),
            Self::Bin(name) => name.clone(),
            Self::Test(name) => format!("test::{name}"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ProjectCommand {
    Check,
    Build,
    Run,
    Clean,
}

#[derive(Debug)]
pub(crate) struct ProjectOptions {
    pub command: ProjectCommand,
    pub manifest: Option<PathBuf>,
    pub bin: Option<String>,
    pub interpret: bool,
    pub seed: Option<u64>,
    pub optimization: kakoi_llvm::Optimization,
}

pub(crate) fn parse_project_command(
    args: &[OsString],
) -> Option<Result<ProjectOptions, ProjectError>> {
    let mut position = usize::from(
        args.first()
            .is_some_and(|arg| arg == "--diagnostic-format=json"),
    );
    let command = match args.get(position)?.to_str()? {
        "check" => ProjectCommand::Check,
        "build" => ProjectCommand::Build,
        "run" => ProjectCommand::Run,
        "clean" => ProjectCommand::Clean,
        _ => return None,
    };
    position += 1;

    // A positional source path selects the established single-file command,
    // even when single-file-only options follow it or precede it. Detect that
    // mode before validating project options so the single-file parser remains
    // responsible for its complete command line.
    let mut probe = position;
    while probe < args.len() {
        match args[probe].to_str() {
            Some("--manifest-path" | "--bin" | "--seed" | "--lang" | "-o") => {
                probe = probe.saturating_add(2);
            }
            Some("--diagnostic-format=json" | "--interpret" | "--declarations") => {
                probe += 1;
            }
            Some(flag) if flag.starts_with('-') => probe += 1,
            _ => return None,
        }
    }

    let mut manifest = None;
    let mut bin = None;
    let mut interpret = false;
    let mut seed = None;
    let mut optimization = None;
    let mut source = None;
    while position < args.len() {
        let argument = &args[position];
        match argument.to_str() {
            Some("--diagnostic-format=json") => {}
            Some("--manifest-path") if manifest.is_none() => {
                position += 1;
                let Some(path) = args.get(position) else {
                    return Some(Err(ProjectError::new(
                        ".",
                        None,
                        "expected a path after --manifest-path",
                    )));
                };
                manifest = Some(PathBuf::from(path));
            }
            Some("--bin") if bin.is_none() => {
                position += 1;
                let Some(name) = args.get(position).and_then(|value| value.to_str()) else {
                    return Some(Err(ProjectError::new(
                        ".",
                        None,
                        "expected a target name after --bin",
                    )));
                };
                bin = Some(name.to_owned());
            }
            Some("--interpret") if !interpret => interpret = true,
            Some("--seed") if seed.is_none() => {
                position += 1;
                let Some(value) = args.get(position).and_then(|value| value.to_str()) else {
                    return Some(Err(ProjectError::new(
                        ".",
                        None,
                        "expected an integer after --seed",
                    )));
                };
                seed = match value.parse() {
                    Ok(value) => Some(value),
                    Err(_) => {
                        return Some(Err(ProjectError::new(
                            ".",
                            None,
                            "--seed requires an unsigned integer",
                        )));
                    }
                };
            }
            Some(flag) if flag.starts_with("-O") && optimization.is_none() => {
                optimization = Some(match flag {
                    "-O0" => kakoi_llvm::Optimization::O0,
                    "-O1" => kakoi_llvm::Optimization::O1,
                    "-O2" => kakoi_llvm::Optimization::O2,
                    "-O3" => kakoi_llvm::Optimization::O3,
                    _ => {
                        return Some(Err(ProjectError::new(
                            ".",
                            None,
                            "expected -O0, -O1, -O2, or -O3",
                        )));
                    }
                });
            }
            Some("-o") => {
                return Some(Err(ProjectError::new(
                    ".",
                    None,
                    "-o is available only in single-file build mode",
                )));
            }
            Some(flag) if flag.starts_with('-') => {
                return Some(Err(ProjectError::new(
                    ".",
                    None,
                    format!("unsupported project option '{flag}'"),
                )));
            }
            _ if source.is_none() => source = Some(PathBuf::from(argument)),
            _ => return Some(Err(ProjectError::new(".", None, "too many source paths"))),
        }
        position += 1;
    }
    if source.is_some() {
        return None;
    }
    if bin.is_some() && command != ProjectCommand::Run {
        return Some(Err(ProjectError::new(
            ".",
            None,
            "--bin is supported only by kakoi run",
        )));
    }
    if (interpret || seed.is_some()) && command != ProjectCommand::Run {
        return Some(Err(ProjectError::new(
            ".",
            None,
            "--interpret and --seed are supported only by kakoi run",
        )));
    }
    if optimization.is_some() && !matches!(command, ProjectCommand::Build | ProjectCommand::Run) {
        return Some(Err(ProjectError::new(
            ".",
            None,
            "optimization levels are supported only by kakoi build and native kakoi run",
        )));
    }
    if interpret && optimization.is_some() {
        return Some(Err(ProjectError::new(
            ".",
            None,
            "--interpret cannot be combined with an optimization level",
        )));
    }
    Some(Ok(ProjectOptions {
        command,
        manifest,
        bin,
        interpret,
        seed,
        optimization: optimization.unwrap_or_default(),
    }))
}

pub(crate) fn clean_project(manifest: &Path) -> Result<(), ProjectError> {
    let manifest = manifest
        .canonicalize()
        .map_err(|error| ProjectError::io(manifest, error))?;
    let source =
        fs::read_to_string(&manifest).map_err(|error| ProjectError::io(&manifest, error))?;
    parse_manifest(manifest.clone(), &source)?;
    let target = manifest.parent().expect("manifest parent").join("target");
    match fs::symlink_metadata(&target) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            Err(ProjectError::new(
                &target,
                None,
                "refusing to clean a non-directory or symlink target",
            ))
        }
        Ok(_) => fs::remove_dir_all(&target).map_err(|error| ProjectError::io(target, error)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(ProjectError::io(target, error)),
    }
}

fn ensure_project_directory(path: &Path) -> Result<(), ProjectError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => Err(
            ProjectError::new(path, None, "project build directories must not be symlinks"),
        ),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => match fs::create_dir(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let metadata =
                    fs::symlink_metadata(path).map_err(|error| ProjectError::io(path, error))?;
                if metadata.file_type().is_symlink() || !metadata.is_dir() {
                    Err(ProjectError::new(
                        path,
                        None,
                        "project build directories must not be symlinks",
                    ))
                } else {
                    Ok(())
                }
            }
            Err(error) => Err(ProjectError::io(path, error)),
        },
        Err(error) => Err(ProjectError::io(path, error)),
    }
}

fn optimization_name(value: kakoi_llvm::Optimization) -> &'static str {
    match value {
        kakoi_llvm::Optimization::O0 => "O0",
        kakoi_llvm::Optimization::O1 => "O1",
        kakoi_llvm::Optimization::O2 => "O2",
        kakoi_llvm::Optimization::O3 => "O3",
    }
}

fn compiler_build_fingerprint() -> Result<u64, ProjectError> {
    static FINGERPRINT: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    if let Some(fingerprint) = FINGERPRINT.get() {
        return Ok(*fingerprint);
    }
    let executable =
        std::env::current_exe().map_err(|error| ProjectError::io("compiler executable", error))?;
    let bytes = fs::read(&executable).map_err(|error| ProjectError::io(&executable, error))?;
    let fingerprint = kakoi_core::sampling::trace_fingerprint(&bytes);
    let _ = FINGERPRINT.set(fingerprint);
    Ok(fingerprint)
}

fn executable_cache_state(path: &Path, inputs: &str) -> Result<Option<String>, ProjectError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(ProjectError::io(path, error)),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Ok(None);
    }
    let snapshot = kakoi_platform::snapshot(path).map_err(|error| ProjectError::io(path, error))?;
    if snapshot.links != 1 {
        return Ok(None);
    }
    let bytes = fs::read(path).map_err(|error| ProjectError::io(path, error))?;
    Ok(Some(format!(
        "{inputs}:{}:{}:{}",
        snapshot.identity.0,
        snapshot.identity.1,
        kakoi_core::sampling::trace_fingerprint(&bytes)
    )))
}

fn write_project_state(path: &Path, value: &str) -> Result<(), ProjectError> {
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| ProjectError::io(&temporary, error))?;
    if let Err(error) = output
        .write_all(value.as_bytes())
        .and_then(|()| output.sync_all())
    {
        drop(output);
        let _ = fs::remove_file(&temporary);
        return Err(ProjectError::io(&temporary, error));
    }
    drop(output);
    let backup = path.with_extension(format!("previous-{}", std::process::id()));
    let existed = path.exists();
    if existed {
        let metadata = fs::symlink_metadata(path).map_err(|error| ProjectError::io(path, error))?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            let _ = fs::remove_file(&temporary);
            return Err(ProjectError::new(
                path,
                None,
                "project state files must be regular, non-symlink files",
            ));
        }
        if let Err(error) = fs::rename(path, &backup) {
            let _ = fs::remove_file(&temporary);
            return Err(ProjectError::io(path, error));
        }
    }
    if let Err(error) = fs::rename(&temporary, path) {
        if existed {
            let _ = fs::rename(&backup, path);
        }
        let _ = fs::remove_file(&temporary);
        return Err(ProjectError::io(path, error));
    }
    if existed {
        let _ = fs::remove_file(backup);
    }
    Ok(())
}

fn project_error(error: ProjectError, json: bool) -> super::Error {
    if error.message == "could not find Kakoi.toml in this directory or any parent" {
        return (2, error.message);
    }
    let file = PathBuf::from(error.file.file_name().unwrap_or(error.file.as_os_str()));
    crate::diagnostics::project_driver(
        json,
        &file,
        error.span,
        &error.message,
        None,
        error.code,
        error.phase,
    );
    (1, crate::diagnostics::REPORTED_ERROR.to_owned())
}

fn project_error_for(project: &Project, error: ProjectError, json: bool) -> super::Error {
    let context = project.diagnostic_context(&error.file);
    let file = context.as_ref().map_or_else(
        || PathBuf::from(error.file.file_name().unwrap_or(error.file.as_os_str())),
        |(file, _, _)| file.clone(),
    );
    let identity = context
        .as_ref()
        .map(|(_, package, module)| (package.as_str(), module.as_str()));
    crate::diagnostics::project_driver(
        json,
        &file,
        error.span,
        &error.message,
        identity,
        error.code,
        error.phase,
    );
    (1, crate::diagnostics::REPORTED_ERROR.to_owned())
}

#[derive(Debug)]
enum CheckFinding {
    Source(ProjectDiagnostic),
    Project(ProjectError),
}

fn check_finding_key(
    project: &Project,
    finding: &CheckFinding,
) -> (u8, usize, String, String, usize, String, String) {
    match finding {
        CheckFinding::Source(finding) => (
            if finding.diagnostic.phase == 0 {
                u8::MAX
            } else {
                finding.diagnostic.phase
            },
            usize::from(finding.package != project.root_manifest().package.name),
            finding.package.clone(),
            finding.module.clone(),
            finding.diagnostic.span.0,
            finding.diagnostic.code.to_owned(),
            finding.diagnostic.message.clone(),
        ),
        CheckFinding::Project(error) => {
            let context = project.diagnostic_context(&error.file);
            let package = context
                .as_ref()
                .map_or(String::new(), |(_, package, _)| package.clone());
            let module = context
                .as_ref()
                .map_or(String::new(), |(_, _, module)| module.clone());
            (
                error.phase.unwrap_or(4),
                usize::from(!package.is_empty() && package != project.root_manifest().package.name),
                package,
                module,
                error.span.as_ref().map_or(0, |span| span.start),
                error.code.unwrap_or("ModuleError").to_owned(),
                error.message.clone(),
            )
        }
    }
}

fn check_project(project: &Project, targets: Vec<Target>, json: bool) -> Result<u8, super::Error> {
    let mut findings = Vec::new();
    for target in targets {
        let import_findings = project.import_findings_for_check(&target);
        if !import_findings.is_empty() {
            findings.extend(import_findings.into_iter().map(CheckFinding::Project));
            continue;
        }
        let compiled = match project.compose_for_check(target.clone()) {
            Ok(compiled) => compiled,
            Err(error) => {
                findings.push(CheckFinding::Project(error));
                continue;
            }
        };
        let errors = if matches!(target, Target::Library | Target::Test(_)) {
            kakoi_core::validate_declarations(compiled.source.as_bytes()).err()
        } else {
            kakoi_core::check_all(compiled.source.as_bytes()).err()
        };
        if let Some(errors) = errors {
            findings.extend(
                compiled
                    .localized(&errors)
                    .into_iter()
                    .map(CheckFinding::Source),
            );
        }
    }
    if findings.is_empty() {
        return Ok(0);
    }
    findings.sort_by_key(|finding| check_finding_key(project, finding));
    findings.dedup_by(|left, right| {
        check_finding_key(project, left) == check_finding_key(project, right)
    });
    let status = match &findings[0] {
        CheckFinding::Source(finding) => crate::diagnostics::status(finding.diagnostic.code),
        CheckFinding::Project(error) => error.code.map_or(1, crate::diagnostics::status),
    };
    for finding in findings {
        match finding {
            CheckFinding::Source(finding) => {
                let _ = crate::diagnostics::report_project(
                    &finding.file,
                    finding.source.as_bytes(),
                    std::slice::from_ref(&finding.diagnostic),
                    json,
                    &finding.package,
                    &finding.module,
                    &finding.cross_file,
                );
            }
            CheckFinding::Project(error) => {
                let _ = project_error_for(project, error, json);
            }
        }
    }
    Err((status, crate::diagnostics::REPORTED_ERROR.to_owned()))
}

fn compile_target(
    project: &Project,
    target: Target,
    options: &ProjectOptions,
    emit: bool,
    json: bool,
) -> Result<Option<PathBuf>, super::Error> {
    let compiled = if options.command == ProjectCommand::Check {
        project.compose_for_check(target.clone())
    } else {
        project.compose(target.clone())
    }
    .map_err(|error| project_error_for(project, error, json))?;
    let manifest = project.root_manifest();
    let root = manifest.path.parent().expect("manifest parent");
    if matches!(target, Target::Library | Target::Test(_)) {
        if emit && matches!(target, Target::Library) {
            let target_dir = root.join("target");
            let internal = target_dir.join(".kakoi");
            ensure_project_directory(&target_dir)
                .map_err(|error| project_error_for(project, error, json))?;
            ensure_project_directory(&internal)
                .map_err(|error| project_error_for(project, error, json))?;
            let host = kakoi_llvm::Target::host().map_err(super::failed)?;
            let fingerprint = format!(
                "{}:{}:{}:{}:{}:{}:{}",
                compiler_build_fingerprint()
                    .map_err(|error| project_error_for(project, error, json))?,
                manifest.package.version,
                manifest.package.edition,
                host.triple,
                optimization_name(options.optimization),
                project
                    .manifest_fingerprint()
                    .map_err(|error| project_error_for(project, error, json))?,
                kakoi_core::sampling::trace_fingerprint(compiled.source.as_bytes())
            );
            let fingerprint_path = internal.join("library.fingerprint");
            let source_path = internal.join("library.source");
            let regular = |path: &Path| {
                fs::symlink_metadata(path)
                    .is_ok_and(|metadata| metadata.is_file() && !metadata.file_type().is_symlink())
            };
            if regular(&fingerprint_path)
                && regular(&source_path)
                && fs::read_to_string(&fingerprint_path).is_ok_and(|stored| stored == fingerprint)
                && fs::read_to_string(&source_path).is_ok_and(|stored| stored == compiled.source)
            {
                return Ok(None);
            }
            if let Err(errors) = kakoi_core::validate_declarations(compiled.source.as_bytes()) {
                compiled.report(&errors, json);
                return Err((
                    crate::diagnostics::status(errors[0].code),
                    crate::diagnostics::REPORTED_ERROR.to_owned(),
                ));
            }
            write_project_state(&source_path, &compiled.source)
                .map_err(|error| project_error_for(project, error, json))?;
            write_project_state(&fingerprint_path, &fingerprint)
                .map_err(|error| project_error_for(project, error, json))?;
            return Ok(None);
        }
        if let Err(errors) = kakoi_core::validate_declarations(compiled.source.as_bytes()) {
            compiled.report(&errors, json);
            return Err((
                crate::diagnostics::status(errors[0].code),
                crate::diagnostics::REPORTED_ERROR.to_owned(),
            ));
        }
        return Ok(None);
    }
    let program = match kakoi_core::check_all(compiled.source.as_bytes()) {
        Ok(program) => program,
        Err(errors) => {
            compiled.report(&errors, json);
            return Err((
                crate::diagnostics::status(errors[0].code),
                crate::diagnostics::REPORTED_ERROR.to_owned(),
            ));
        }
    };
    if !emit {
        return Ok(None);
    }
    let target_dir = root.join("target");
    let internal = target_dir.join(".kakoi");
    ensure_project_directory(&target_dir)
        .map_err(|error| project_error_for(project, error, json))?;
    ensure_project_directory(&internal).map_err(|error| project_error_for(project, error, json))?;
    let host = kakoi_llvm::Target::host().map_err(super::failed)?;
    let name = match &target {
        Target::Main => manifest.package.name.clone(),
        Target::Bin(name) => name.clone(),
        Target::Library | Target::Test(_) => unreachable!(),
    };
    let artifact = target_dir.join(format!("{name}{}", host.executable_extension));
    let fingerprint = format!(
        "{}:{}:{}:{}:{}:{:?}:{}:{}:{}",
        compiler_build_fingerprint().map_err(|error| project_error_for(project, error, json))?,
        manifest.package.version,
        manifest.package.edition,
        host.triple,
        optimization_name(options.optimization),
        options.seed,
        project
            .manifest_fingerprint()
            .map_err(|error| project_error_for(project, error, json))?,
        compiled.units.len(),
        kakoi_core::sampling::trace_fingerprint(compiled.source.as_bytes())
    );
    let fingerprint_path = internal.join(format!("{name}.fingerprint"));
    let cached_fingerprint = fs::symlink_metadata(&fingerprint_path)
        .is_ok_and(|metadata| metadata.is_file() && !metadata.file_type().is_symlink());
    let cached_state = executable_cache_state(&artifact, &fingerprint)
        .map_err(|error| project_error_for(project, error, json))?;
    if cached_fingerprint
        && cached_state.is_some_and(|state| {
            fs::read_to_string(&fingerprint_path).is_ok_and(|stored| stored == state)
        })
    {
        return Ok(Some(artifact));
    }
    let temp = internal.join(format!("build-{name}-{}", std::process::id()));
    if temp.exists() {
        return Err((5, "project build directory already exists".into()));
    }
    fs::create_dir(&temp).map_err(super::failed)?;
    let trace = kakoi_core::sampling::trace_fingerprint(compiled.source.as_bytes());
    let result = if options.command == ProjectCommand::Run {
        kakoi_llvm::emit_for_run_traced(&program, &temp, options.optimization, options.seed, trace)
    } else {
        kakoi_llvm::emit_with_trace(
            &program,
            kakoi_llvm::Emit::Exe,
            &temp,
            options.optimization,
            trace,
        )
    }
    .map_err(super::failed);
    let built = match result {
        Ok(path) => path,
        Err(error) => {
            let _ = fs::remove_dir_all(&temp);
            return Err(error);
        }
    };
    let backup = internal.join(format!("previous-{name}-{}", std::process::id()));
    let had_previous = artifact.exists();
    if had_previous {
        fs::rename(&artifact, &backup).map_err(super::failed)?;
    }
    if let Err(error) = fs::rename(&built, &artifact) {
        if had_previous {
            let _ = fs::rename(&backup, &artifact);
        }
        let _ = fs::remove_dir_all(&temp);
        return Err(super::failed(error));
    }
    let published_state = match executable_cache_state(&artifact, &fingerprint) {
        Ok(Some(state)) => state,
        Ok(None) => {
            let _ = fs::remove_file(&artifact);
            if had_previous {
                let _ = fs::rename(&backup, &artifact);
            }
            let _ = fs::remove_dir_all(&temp);
            return Err((
                5,
                "published project artifact is not a private regular file".into(),
            ));
        }
        Err(error) => {
            let _ = fs::remove_file(&artifact);
            if had_previous {
                let _ = fs::rename(&backup, &artifact);
            }
            let _ = fs::remove_dir_all(&temp);
            return Err(project_error_for(project, error, json));
        }
    };
    if let Err(error) = write_project_state(&fingerprint_path, &published_state) {
        let _ = fs::remove_file(&artifact);
        if had_previous {
            let _ = fs::rename(&backup, &artifact);
        }
        let _ = fs::remove_dir_all(&temp);
        return Err(project_error_for(project, error, json));
    }
    if had_previous {
        let _ = fs::remove_file(backup);
    }
    let _ = fs::remove_dir_all(temp);
    Ok(Some(artifact))
}

pub(crate) fn execute_project(options: ProjectOptions, json: bool) -> Result<u8, super::Error> {
    let cwd = std::env::current_dir().map_err(super::failed)?;
    let manifest = discover_manifest(&cwd, options.manifest.clone())
        .map_err(|error| project_error(error, json))?;
    if options.command == ProjectCommand::Clean {
        clean_project(&manifest).map_err(|error| project_error(error, json))?;
        return Ok(0);
    }
    let project = Project::load(&manifest).map_err(|error| project_error(error, json))?;
    if options.command == ProjectCommand::Run {
        let target = options.bin.clone().map_or(Target::Main, Target::Bin);
        project
            .require_run_target(&target)
            .map_err(|error| project_error_for(&project, error, json))?;
        let compiled = project
            .compose(target.clone())
            .map_err(|error| project_error_for(&project, error, json))?;
        if options.interpret {
            let program = kakoi_core::check_all(compiled.source.as_bytes()).map_err(|errors| {
                compiled.report(&errors, json);
                (
                    crate::diagnostics::status(errors[0].code),
                    crate::diagnostics::REPORTED_ERROR.to_owned(),
                )
            })?;
            let mut choices = options.seed.map_or_else(
                kakoi_core::sampling::Choices::from_env,
                kakoi_core::sampling::Choices::seeded_from_env,
            );
            choices
                .bind_program(kakoi_core::sampling::trace_fingerprint(
                    compiled.source.as_bytes(),
                ))
                .map_err(|code| (1, format!("Kakoi runtime error: {code}")))?;
            program
                .interpret_with(io::stdout().lock(), &mut choices)
                .map_err(|error| {
                    if let Some(cause) = error
                        .get_ref()
                        .and_then(|cause| cause.downcast_ref::<kakoi_core::ir::RuntimeError>())
                    {
                        (cause.exit_status(), format!("Kakoi runtime error: {error}"))
                    } else {
                        kakoi_core::output_failure(error)
                    }
                })?;
            return Ok(0);
        }
        let executable = compile_target(&project, target, &options, true, json)?
            .ok_or_else(|| (5, "missing executable artifact".into()))?;
        let status = Command::new(executable)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status()
            .map_err(super::failed)?;
        return Ok(status.code().unwrap_or(5) as u8);
    }
    let emit = options.command == ProjectCommand::Build;
    let targets = if options.command == ProjectCommand::Check {
        project.check_targets()
    } else {
        project.standard_targets()
    }
    .map_err(|error| project_error_for(&project, error, json))?;
    if options.command == ProjectCommand::Check {
        return check_project(&project, targets, json);
    }
    for target in targets {
        compile_target(&project, target, &options, emit, json)?;
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn manifest(body: &str) -> Result<Manifest, ProjectError> {
        parse_manifest(PathBuf::from("/workspace/demo/Kakoi.toml"), body)
    }

    fn temp_dir(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "kakoi-project-test-{}-{label}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn strict_manifest_accepts_semver_and_path_dependencies() {
        let parsed = manifest(
            r#"
[package]
name = "hello_world"
version = "1.2.3-alpha.1+build.9"
edition = "0.4.0"

[dependencies]
booking = { path = "../booking" }
"#,
        )
        .unwrap();
        assert_eq!(parsed.package.name, "hello_world");
        assert_eq!(parsed.package.version.to_string(), "1.2.3-alpha.1+build.9");
        assert_eq!(
            parsed.dependencies["booking"].path,
            PathBuf::from("../booking")
        );
    }

    #[test]
    fn strict_manifest_rejects_every_unsupported_shape() {
        let cases = [
            (
                "[package]\nname='Demo'\nversion='1.0.0'\nedition='0.4.0'",
                "package name",
            ),
            (
                "[package]\nname='demo-app'\nversion='1.0.0'\nedition='0.4.0'",
                "package name",
            ),
            (
                "[package]\nname='demo'\nversion='v1.0.0'\nedition='0.4.0'",
                "SemVer",
            ),
            (
                "[package]\nname='demo'\nversion='1.0'\nedition='0.4.0'",
                "SemVer",
            ),
            (
                "[package]\nname='demo'\nversion='1.0.0'\nedition='0.3.0'",
                "edition",
            ),
            ("[package]\nname='demo'\nversion='1.0.0'", "edition"),
            (
                "[package]\nname='demo'\nversion='1.0.0'\nedition='0.4.0'\nauthors=[]",
                "unknown key",
            ),
            (
                "[package]\nname='demo'\nversion='1.0.0'\nedition='0.4.0'\n[workspace]",
                "unknown table",
            ),
            (
                "[package]\nname='demo'\nversion='1.0.0'\nedition='0.4.0'\n[dependencies]\nlib='1'",
                "inline table",
            ),
            (
                "[package]\nname='demo'\nversion='1.0.0'\nedition='0.4.0'\n[dependencies]\nlib={path='../lib', version='1'}",
                "unknown key",
            ),
        ];
        for (body, expected) in cases {
            let error = manifest(body).unwrap_err();
            assert!(error.message.contains(expected), "{body}: {error:?}");
            assert_eq!(error.file, PathBuf::from("/workspace/demo/Kakoi.toml"));
            assert!(error.span.is_some(), "{body}: {error:?}");
        }
    }

    #[test]
    fn manifest_discovery_uses_nearest_parent_and_explicit_file() {
        let root = temp_dir("discovery");
        let nested = root.join("outer/inner/src");
        fs::create_dir_all(&nested).unwrap();
        fs::write(root.join("outer/Kakoi.toml"), "outer").unwrap();
        fs::write(root.join("outer/inner/Kakoi.toml"), "inner").unwrap();

        assert_eq!(
            discover_manifest(&nested, None).unwrap(),
            root.join("outer/inner/Kakoi.toml").canonicalize().unwrap()
        );
        assert_eq!(
            discover_manifest(&nested, Some(root.join("outer/Kakoi.toml"))).unwrap(),
            root.join("outer/Kakoi.toml").canonicalize().unwrap()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn package_graph_rejects_dependency_name_mismatch_and_cycles() {
        let root = temp_dir("graph");
        let app = root.join("app");
        let lib = root.join("lib");
        fs::create_dir_all(&app).unwrap();
        fs::create_dir_all(&lib).unwrap();
        fs::write(
            app.join("Kakoi.toml"),
            "[package]\nname='app'\nversion='1.0.0'\nedition='0.4.0'\n[dependencies]\nwrong={path='../lib'}\n",
        )
        .unwrap();
        fs::write(
            lib.join("Kakoi.toml"),
            "[package]\nname='actual'\nversion='1.0.0'\nedition='0.4.0'\n",
        )
        .unwrap();
        let mismatch = PackageGraph::load(&app.join("Kakoi.toml")).unwrap_err();
        assert!(mismatch.message.contains("dependency key 'wrong'"));
        assert!(mismatch.message.contains("'actual'"));

        fs::write(
            app.join("Kakoi.toml"),
            "[package]\nname='app'\nversion='1.0.0'\nedition='0.4.0'\n[dependencies]\nactual={path='../lib'}\n",
        )
        .unwrap();
        fs::write(
            lib.join("Kakoi.toml"),
            "[package]\nname='actual'\nversion='1.0.0'\nedition='0.4.0'\n[dependencies]\napp={path='../app'}\n",
        )
        .unwrap();
        let cycle = PackageGraph::load(&app.join("Kakoi.toml")).unwrap_err();
        assert!(cycle.message.contains("dependency cycle"));
        assert_eq!(cycle.code, Some("DependencyCycle"));
        assert_eq!(cycle.phase, Some(4));
        assert!(cycle.span.is_some());
        assert_eq!(cycle.file, lib.join("Kakoi.toml").canonicalize().unwrap());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scaffolding_creates_deterministic_binary_and_library_projects() {
        let root = temp_dir("scaffold");
        let binary = root.join("hello_world");
        scaffold(Scaffold {
            directory: binary.clone(),
            name: None,
            library: false,
            initialize: false,
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(binary.join("Kakoi.toml")).unwrap(),
            "[package]\nname = \"hello_world\"\nversion = \"0.1.0\"\nedition = \"0.4.0\"\n\n[dependencies]\n"
        );
        assert_eq!(
            fs::read_to_string(binary.join("src/main.koi")).unwrap(),
            "fn main() {\n    print(\"Hello, world!\");\n}\n"
        );
        assert_eq!(
            fs::read_to_string(binary.join(".gitignore")).unwrap(),
            "/target/\n"
        );
        assert!(!binary.join(".git").exists());

        let library = root.join("sdk-files");
        fs::create_dir_all(&library).unwrap();
        scaffold(Scaffold {
            directory: library.clone(),
            name: Some("sdk".into()),
            library: true,
            initialize: true,
        })
        .unwrap();
        let source = fs::read_to_string(library.join("src/lib.koi")).unwrap();
        assert!(source.contains("pub fn add"));
        assert!(source.contains("test fn adds_two_numbers"));
        assert!(source.contains("assert_eq"));
        assert!(!library.join("src/main.koi").exists());
        let project = Project::load(&library.join("Kakoi.toml")).unwrap();
        let compiled = project.compose_for_check(Target::Library).unwrap();
        kakoi_core::validate_declarations(compiled.source.as_bytes()).unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scaffolding_rejects_invalid_names_and_never_overwrites_or_leaves_partial_files() {
        let root = temp_dir("scaffold-errors");
        let invalid = root.join("hello-world");
        let error = scaffold(Scaffold {
            directory: invalid.clone(),
            name: None,
            library: false,
            initialize: false,
        })
        .unwrap_err();
        assert!(error.message.contains("--name"));
        assert!(!invalid.exists());

        let occupied = root.join("occupied");
        fs::create_dir_all(occupied.join("src")).unwrap();
        fs::write(occupied.join("src/main.koi"), "keep me").unwrap();
        let error = scaffold(Scaffold {
            directory: occupied.clone(),
            name: None,
            library: false,
            initialize: true,
        })
        .unwrap_err();
        assert!(error.message.contains("refusing to overwrite"));
        assert_eq!(
            fs::read_to_string(occupied.join("src/main.koi")).unwrap(),
            "keep me"
        );
        assert!(!occupied.join("Kakoi.toml").exists());
        assert!(!occupied.join(".gitignore").exists());
        fs::remove_dir_all(root).unwrap();
    }

    fn write_project(root: &Path, name: &str) {
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("Kakoi.toml"),
            format!("[package]\nname='{name}'\nversion='1.0.0'\nedition='0.4.0'\n[dependencies]\n"),
        )
        .unwrap();
    }

    #[test]
    fn module_graph_composes_only_explicitly_reachable_public_declarations() {
        let root = temp_dir("modules");
        write_project(&root, "app");
        fs::write(
            root.join("src/main.koi"),
            "use app::greeting::greet;\nfn main() { greet(); }\n",
        )
        .unwrap();
        fs::write(
            root.join("src/greeting.koi"),
            "pub fn greet() { print(\"hello\"); }\n",
        )
        .unwrap();
        fs::write(root.join("src/unused.koi"), "this is not Kakoi").unwrap();

        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let compiled = project.compose(Target::Main).unwrap();
        let program = kakoi_core::check_all(compiled.source.as_bytes()).unwrap();
        let mut output = Vec::new();
        program.interpret(&mut output).unwrap();
        assert_eq!(output, b"hello\n");
        assert_eq!(compiled.units.len(), 2);
        assert!(compiled.source.contains("fn main"));
        assert!(!compiled.source.contains("use app"));
        assert!(!compiled.source.contains("pub fn"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn module_graph_rejects_private_imports_and_import_cycles() {
        let root = temp_dir("module-errors");
        write_project(&root, "app");
        fs::write(
            root.join("src/main.koi"),
            "use app::a::hidden;\nfn main() { hidden(); }\n",
        )
        .unwrap();
        fs::write(root.join("src/a.koi"), "fn hidden() {}\n").unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let private = project.compose(Target::Main).unwrap_err();
        assert!(private.message.contains("private"));

        fs::write(
            root.join("src/main.koi"),
            "use app::a::start;\nfn main() { start(); }\n",
        )
        .unwrap();
        fs::write(
            root.join("src/a.koi"),
            "use app::b::finish;\npub fn start() { finish(); }\n",
        )
        .unwrap();
        fs::write(
            root.join("src/b.koi"),
            "use app::a::start;\npub fn finish() { start(); }\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let cycle = project.compose(Target::Main).unwrap_err();
        assert!(cycle.message.contains("module import cycle"));
        assert_eq!(cycle.code, Some("DependencyCycle"));
        assert_eq!(cycle.phase, Some(4));
        assert!(cycle.span.is_some());
        assert_eq!(cycle.file, root.join("src/b.koi").canonicalize().unwrap());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn contextual_words_and_primitive_metadata_remain_compatible_in_projects() {
        let root = temp_dir("contextual-project-words");
        write_project(&root, "app");
        fs::write(
            root.join("src/main.koi"),
            "type use is int;\nfn pub() -> use { return 1; }\nfn as() -> int { return 2; }\nfn test() -> int { return 3; }\nfn main() { print(pub(), as(), test()); }\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let compiled = project.compose(Target::Main).unwrap();
        let program = kakoi_core::check_all(compiled.source.as_bytes()).unwrap();
        let mut output = Vec::new();
        program.interpret(&mut output).unwrap();
        assert_eq!(output, b"1 2 3\n");

        fs::write(
            root.join("src/main.koi"),
            "fn main() { print(bool::size); }\n",
        )
        .unwrap();
        let compiled = project.compose(Target::Main).unwrap();
        let program = kakoi_core::check_all(compiled.source.as_bytes()).unwrap();
        let mut output = Vec::new();
        program.interpret(&mut output).unwrap();
        assert_eq!(output, b"2\n");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn each_module_is_parsed_as_an_independent_source_file() {
        let root = temp_dir("module-syntax-boundary");
        write_project(&root, "app");
        fs::write(root.join("src/a.koi"), "pub fn value() { print(1);\n").unwrap();
        fs::write(
            root.join("src/main.koi"),
            "}\nuse app::a::value;\nfn main() { value(); }\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert_eq!(error.code, Some("SyntaxError"));
        assert_eq!(error.file, root.join("src/a.koi").canonicalize().unwrap());
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn module_graph_rejects_symlinked_source_entries() {
        use std::os::unix::fs::symlink;
        let root = temp_dir("module-symlink");
        write_project(&root, "app");
        fs::write(
            root.join("src/main.koi"),
            "use app::linked::value;\nfn main() { value(); }\n",
        )
        .unwrap();
        fs::write(root.join("real.koi"), "pub fn value() {}\n").unwrap();
        symlink(root.join("real.koi"), root.join("src/linked.koi")).unwrap();
        let error = Project::load(&root.join("Kakoi.toml")).unwrap_err();
        assert!(error.message.contains("symlink"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn path_dependency_imports_preserve_aliases_and_nominal_identity() {
        let root = temp_dir("dependency-types");
        let app = root.join("app");
        let sdk = root.join("sdk");
        write_project(&app, "app");
        write_project(&sdk, "sdk");
        fs::write(
            app.join("Kakoi.toml"),
            "[package]\nname='app'\nversion='1.0.0'\nedition='0.4.0'\n[dependencies]\nsdk={path='../sdk'}\n",
        )
        .unwrap();
        fs::write(
            sdk.join("src/lib.koi"),
            "pub type Count is int;\npub fn increment(value: Count) -> Count { return value + 1; }\n",
        )
        .unwrap();
        fs::write(
            app.join("src/main.koi"),
            "use sdk::Count;\nuse sdk::increment as next;\nfn main() { let value: Count = 4; print(next(value)); }\n",
        )
        .unwrap();
        let project = Project::load(&app.join("Kakoi.toml")).unwrap();
        let compiled = project.compose(Target::Main).unwrap();
        let program = kakoi_core::check_all(compiled.source.as_bytes()).unwrap();
        let mut output = Vec::new();
        program.interpret(&mut output).unwrap();
        assert_eq!(output, b"5\n");

        fs::write(
            sdk.join("src/lib.koi"),
            "pub type Left is int;\npub type Right is int;\npub fn take(value: Left) {}\n",
        )
        .unwrap();
        fs::write(
            app.join("src/main.koi"),
            "use sdk::Right;\nuse sdk::take;\nfn main() { let value: Right = 1; take(value); }\n",
        )
        .unwrap();
        let project = Project::load(&app.join("Kakoi.toml")).unwrap();
        let compiled = project.compose(Target::Main).unwrap();
        let errors = kakoi_core::check_all(compiled.source.as_bytes()).unwrap_err();
        assert!(errors.iter().any(|error| error.code == "WrongType"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn public_api_cannot_expose_private_types() {
        let root = temp_dir("private-leak");
        let app = root.join("app");
        let sdk = root.join("sdk");
        write_project(&app, "app");
        write_project(&sdk, "sdk");
        fs::write(
            app.join("Kakoi.toml"),
            "[package]\nname='app'\nversion='1.0.0'\nedition='0.4.0'\n[dependencies]\nsdk={path='../sdk'}\n",
        )
        .unwrap();
        fs::write(
            sdk.join("src/lib.koi"),
            "type Secret is int;\npub fn reveal() -> Secret { return 1; }\n",
        )
        .unwrap();
        fs::write(
            app.join("src/main.koi"),
            "use sdk::reveal;\nfn main() { print(reveal()); }\n",
        )
        .unwrap();
        let project = Project::load(&app.join("Kakoi.toml")).unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(error.message.contains("public API"));
        assert!(error.message.contains("private type 'Secret'"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn imports_cannot_skip_a_direct_dependency() {
        let root = temp_dir("transitive");
        let app = root.join("app");
        let facade = root.join("facade");
        let shared = root.join("shared");
        write_project(&app, "app");
        write_project(&facade, "facade");
        write_project(&shared, "shared");
        fs::write(
            app.join("Kakoi.toml"),
            "[package]\nname='app'\nversion='1.0.0'\nedition='0.4.0'\n[dependencies]\nfacade={path='../facade'}\n",
        )
        .unwrap();
        fs::write(
            facade.join("Kakoi.toml"),
            "[package]\nname='facade'\nversion='1.0.0'\nedition='0.4.0'\n[dependencies]\nshared={path='../shared'}\n",
        )
        .unwrap();
        fs::write(shared.join("src/lib.koi"), "pub type Id is int;\n").unwrap();
        fs::write(facade.join("src/lib.koi"), "pub fn ready() {}\n").unwrap();
        fs::write(
            app.join("src/main.koi"),
            "use shared::Id;\nfn main() { let id: Id = 1; print(id); }\n",
        )
        .unwrap();
        let project = Project::load(&app.join("Kakoi.toml")).unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(error.message.contains("not a direct dependency"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nested_dependency_diagnostics_use_the_deepest_package_root() {
        let root = temp_dir("nested-diagnostic-context");
        let dependency = root.join("src/dep");
        write_project(&root, "app");
        write_project(&dependency, "dep");
        fs::write(
            root.join("Kakoi.toml"),
            "[package]\nname='app'\nversion='1.0.0'\nedition='0.4.0'\n[dependencies]\ndep={path='src/dep'}\n",
        )
        .unwrap();
        fs::write(root.join("src/main.koi"), "fn main() {}\n").unwrap();
        fs::write(
            dependency.join("src/lib.koi"),
            "pub fn value() -> int { return 1; }\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let context = project
            .diagnostic_context(&dependency.join("src/lib.koi"))
            .unwrap();
        assert_eq!(context.0, PathBuf::from("src/lib.koi"));
        assert_eq!(context.1, "dep");
        assert_eq!(context.2, "");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn executable_only_dependencies_are_not_importable() {
        let root = temp_dir("executable-dependency");
        let app = root.join("app");
        let tool = root.join("tool");
        write_project(&app, "app");
        write_project(&tool, "tool");
        fs::write(
            app.join("Kakoi.toml"),
            "[package]\nname='app'\nversion='1.0.0'\nedition='0.4.0'\n[dependencies]\ntool={path='../tool'}\n",
        )
        .unwrap();
        fs::write(
            tool.join("src/util.koi"),
            "pub fn value() -> int { return 1; }\n",
        )
        .unwrap();
        fs::write(
            app.join("src/main.koi"),
            "use tool::util::value;\nfn main() { print(value()); }\n",
        )
        .unwrap();
        let project = Project::load(&app.join("Kakoi.toml")).unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(error.message.contains("has no src/lib.koi"), "{error:?}");

        fs::write(tool.join("src/lib.koi"), "pub fn library() {}\n").unwrap();
        fs::write(
            tool.join("src/main.koi"),
            "pub fn leaked() -> int { return 2; }\n",
        )
        .unwrap();
        fs::write(
            app.join("src/main.koi"),
            "use tool::main::leaked;\nfn main() { print(leaked()); }\n",
        )
        .unwrap();
        let project = Project::load(&app.join("Kakoi.toml")).unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(error.message.contains("not importable"), "{error:?}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn imported_structs_hide_private_fields_and_construction() {
        let root = temp_dir("private-fields");
        let app = root.join("app");
        let sdk = root.join("sdk");
        write_project(&app, "app");
        write_project(&sdk, "sdk");
        fs::write(
            app.join("Kakoi.toml"),
            "[package]\nname='app'\nversion='1.0.0'\nedition='0.4.0'\n[dependencies]\nsdk={path='../sdk'}\n",
        )
        .unwrap();
        fs::write(
            sdk.join("src/lib.koi"),
            "pub type Pair is struct { pub left: int; right: int; };\npub fn pair() -> Pair { return { left: 1, right: 2 }; }\n",
        )
        .unwrap();
        for source in [
            "use sdk::Pair;\nfn main() { let value: Pair = { left: 1, right: 2 }; }\n",
            "use sdk::Pair;\nuse sdk::pair;\nfn main() { let value: Pair = pair(); print(value.right); }\n",
        ] {
            fs::write(app.join("src/main.koi"), source).unwrap();
            let project = Project::load(&app.join("Kakoi.toml")).unwrap();
            let error = project.compose(Target::Main).unwrap_err();
            assert!(error.message.contains("private field"), "{error:?}");
        }
        fs::write(
            app.join("src/main.koi"),
            "use sdk::Pair;\nuse sdk::pair;\nfn main() { let value: Pair = pair(); print(value.left); }\n",
        )
        .unwrap();
        let project = Project::load(&app.join("Kakoi.toml")).unwrap();
        let compiled = project.compose(Target::Main).unwrap();
        assert!(kakoi_core::check_all(compiled.source.as_bytes()).is_ok());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn project_command_options_select_manifest_targets_and_reject_single_file_output() {
        let parsed = parse_project_command(&[
            OsString::from("run"),
            OsString::from("--manifest-path"),
            OsString::from("demo/Kakoi.toml"),
            OsString::from("--bin"),
            OsString::from("worker"),
            OsString::from("--interpret"),
            OsString::from("--seed"),
            OsString::from("7"),
        ])
        .unwrap()
        .unwrap();
        assert_eq!(parsed.command, ProjectCommand::Run);
        assert_eq!(parsed.manifest, Some(PathBuf::from("demo/Kakoi.toml")));
        assert_eq!(parsed.bin.as_deref(), Some("worker"));
        assert!(parsed.interpret);
        assert_eq!(parsed.seed, Some(7));

        assert!(
            parse_project_command(&[OsString::from("check"), OsString::from("file.koi")]).is_none()
        );
        assert!(
            parse_project_command(&[
                OsString::from("check"),
                OsString::from("file.koi"),
                OsString::from("--lang"),
                OsString::from("ja"),
            ])
            .is_none()
        );
        assert!(
            parse_project_command(&[
                OsString::from("build"),
                OsString::from("-o"),
                OsString::from("out"),
                OsString::from("file.koi"),
            ])
            .is_none()
        );
        let error = parse_project_command(&[
            OsString::from("build"),
            OsString::from("--manifest-path"),
            OsString::from("Kakoi.toml"),
            OsString::from("-o"),
            OsString::from("out"),
        ])
        .unwrap()
        .unwrap_err();
        assert!(error.message.contains("single-file"));
    }

    #[test]
    fn project_check_discovers_all_standard_targets_and_clean_is_scoped() {
        let root = temp_dir("commands");
        write_project(&root, "app");
        fs::create_dir_all(root.join("src/bin")).unwrap();
        fs::write(root.join("src/lib.koi"), "pub type Id is int;\n").unwrap();
        fs::write(root.join("src/main.koi"), "fn main() {}\n").unwrap();
        fs::write(root.join("src/bin/worker.koi"), "fn main() {}\n").unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        assert_eq!(
            project
                .standard_targets()
                .unwrap()
                .iter()
                .map(Target::name)
                .collect::<Vec<_>>(),
            ["library", "app", "worker"]
        );
        for target in project.standard_targets().unwrap() {
            let compiled = project.compose(target.clone()).unwrap();
            if matches!(target, Target::Library) {
                kakoi_core::validate_declarations(compiled.source.as_bytes()).unwrap();
            } else {
                kakoi_core::check_all(compiled.source.as_bytes()).unwrap();
            }
        }

        fs::create_dir_all(root.join("target/.kakoi")).unwrap();
        fs::write(root.join("target/keep-no"), "artifact").unwrap();
        fs::write(root.join("source.txt"), "keep").unwrap();
        clean_project(&root.join("Kakoi.toml")).unwrap();
        assert!(!root.join("target").exists());
        assert_eq!(fs::read_to_string(root.join("source.txt")).unwrap(), "keep");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn documented_hello_world_project_is_runnable() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/hello_world");
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let compiled = project.compose(Target::Main).unwrap();
        let program = kakoi_core::check_all(compiled.source.as_bytes()).unwrap();
        let mut output = Vec::new();
        program.interpret(&mut output).unwrap();
        assert_eq!(output, b"Hello, world!\n");
    }

    #[test]
    fn module_aliases_enforce_visibility_and_field_names_do_not_capture_declarations() {
        let root = temp_dir("alias-visibility");
        write_project(&root, "app");
        fs::write(
            root.join("src/secret.koi"),
            "fn hidden() {}\npub type Pair is struct { pub value: int; };\npub type Secret is struct { hidden: int; pub shown: int; };\npub fn pair() -> Pair { return { value: 1 }; }\npub fn secret() -> Secret { return { hidden: 7, shown: 1 }; }\n",
        )
        .unwrap();
        fs::write(
            root.join("src/main.koi"),
            "use app::secret as secret;\nfn main() { secret::hidden(); }\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(
            error.message.contains("does not export 'hidden'"),
            "{error:?}"
        );

        fs::write(
            root.join("src/main.koi"),
            "use app::secret as secret;\nfn main() { let item: secret::Secret = secret::secret(); print(item.hidden); }\n",
        )
        .unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(
            error.message.contains("private field 'hidden'"),
            "{error:?}"
        );

        fs::write(
            root.join("src/main.koi"),
            "use app::secret::Secret;\nuse app::secret::secret;\nfn main() { let item: Secret = secret(); print(base(item).hidden); }\n",
        )
        .unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(
            error.message.contains("private field 'hidden'"),
            "{error:?}"
        );

        fs::write(
            root.join("src/main.koi"),
            "use app::secret as secret;\nfn main() { let item: secret::Secret = secret::secret(); print((item).hidden); }\n",
        )
        .unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(
            error.message.contains("private field 'hidden'"),
            "{error:?}"
        );

        fs::write(
            root.join("src/main.koi"),
            "use app::secret::Secret;\nuse app::secret::secret;\nfn main() { print((secret()).hidden); }\n",
        )
        .unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(
            error.message.contains("private field 'hidden'"),
            "{error:?}"
        );

        fs::write(
            root.join("src/main.koi"),
            "use app::secret::Secret;\ntype Alias is Secret;\nfn main() { let item: Alias = { hidden: 7, shown: 1 }; print(item.hidden); }\n",
        )
        .unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(error.message.contains("private field"), "{error:?}");

        fs::write(
            root.join("src/main.koi"),
            "use app::secret::Pair;\nuse app::secret::pair;\nfn value() -> int { return 2; }\nfn count() -> int { return 3; }\nfn main() { let item: Pair = pair(); let count: int = 4; print(item.value, value(), count); }\n",
        )
        .unwrap();
        let compiled = project.compose(Target::Main).unwrap();
        assert!(kakoi_core::check_all(compiled.source.as_bytes()).is_ok());

        fs::write(
            root.join("src/main.koi"),
            "use app::secret::Secret;\ntype Local is struct { hidden: int; };\nfn size() -> int { return 1; }\ntype Status is enum { ready };\nfn main() { let item: Local = { hidden: 2 }; print(item.hidden, Status::size, size()); }\n",
        )
        .unwrap();
        let compiled = project.compose(Target::Main).unwrap();
        assert!(kakoi_core::check_all(compiled.source.as_bytes()).is_ok());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn duplicate_import_bindings_are_rejected() {
        let root = temp_dir("duplicate-import-binding");
        write_project(&root, "app");
        fs::write(
            root.join("src/a.koi"),
            "pub fn value() -> int { return 1; }\n",
        )
        .unwrap();
        fs::write(
            root.join("src/b.koi"),
            "pub fn value() -> int { return 2; }\n",
        )
        .unwrap();
        fs::write(
            root.join("src/main.koi"),
            "use app::a as module;\nuse app::b as module;\nfn main() {}\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(error.message.contains("conflicts with another binding"));
        assert!(error.span.is_some());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn check_collects_independent_import_findings() {
        let root = temp_dir("multiple-import-findings");
        write_project(&root, "app");
        fs::write(root.join("src/a.koi"), "fn hidden_a() {}\n").unwrap();
        fs::write(root.join("src/b.koi"), "fn hidden_b() {}\n").unwrap();
        fs::write(
            root.join("src/main.koi"),
            "use app::a::hidden_a;\nuse app::b::hidden_b;\nfn main() {}\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let findings = project.import_findings_for_check(&Target::Main);
        assert_eq!(findings.len(), 2, "{findings:?}");
        assert!(
            findings
                .iter()
                .any(|error| error.message.contains("hidden_a"))
        );
        assert!(
            findings
                .iter()
                .any(|error| error.message.contains("hidden_b"))
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn contextual_record_literals_cannot_construct_imported_private_fields() {
        let root = temp_dir("private-contextual-record");
        write_project(&root, "app");
        fs::write(
            root.join("src/sdk.koi"),
            "pub type Pair is struct { pub left: int; right: int; };\npub fn consume(value: Pair) { print(value.left); }\n",
        )
        .unwrap();
        fs::write(
            root.join("src/main.koi"),
            "use app::sdk::consume;\nfn main() { consume({ left: 1, right: 2 }); }\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(error.message.contains("private field 'right'"), "{error:?}");

        fs::write(
            root.join("src/model.koi"),
            "pub type Secret is struct { hidden: int; };\n",
        )
        .unwrap();
        fs::write(
            root.join("src/api.koi"),
            "use app::model::Secret;\npub type Alias is Secret;\npub fn consume(value: Secret) {}\n",
        )
        .unwrap();
        fs::write(
            root.join("src/main.koi"),
            "use app::api::consume;\nfn main() { consume(({ hidden: 1 })); }\n",
        )
        .unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(
            error.message.contains("private field 'hidden'"),
            "{error:?}"
        );

        fs::write(
            root.join("src/main.koi"),
            "use app::api::Alias;\nfn main() { let value: Alias = { hidden: 1 }; print(value.hidden); }\n",
        )
        .unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(error.message.contains("private field"), "{error:?}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn qualified_signature_types_retain_private_field_identity() {
        let root = temp_dir("qualified-private-signatures");
        write_project(&root, "app");
        fs::write(
            root.join("src/model.koi"),
            "pub type Secret is struct { hidden: int; };\npub fn make() -> Secret { return { hidden: 1 }; }\n",
        )
        .unwrap();
        fs::write(
            root.join("src/api.koi"),
            "use app::model as model;\npub fn consume(value: model::Secret) {}\npub fn produce() -> model::Secret { return model::make(); }\n",
        )
        .unwrap();

        fs::write(
            root.join("src/main.koi"),
            "use app::api::consume;\nfn main() { consume({ hidden: 1 }); }\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(
            error.message.contains("private field 'hidden'"),
            "{error:?}"
        );

        fs::write(
            root.join("src/main.koi"),
            "use app::api::produce;\nfn main() { print(produce().hidden); }\n",
        )
        .unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert!(
            error.message.contains("private field 'hidden'"),
            "{error:?}"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn private_field_tracking_respects_function_and_nested_scopes() {
        let root = temp_dir("private-field-scopes");
        write_project(&root, "app");
        fs::write(
            root.join("src/model.koi"),
            "pub type Secret is struct { hidden: int; };\npub fn make() -> Secret { return { hidden: 1 }; }\n",
        )
        .unwrap();
        fs::write(
            root.join("src/main.koi"),
            "use app::model::Secret;\nuse app::model::make;\nfn first() { let value: Secret = make(); }\nfn second() { let value: struct { hidden: int; } = { hidden: 2 }; print(value.hidden); }\nfn nested() { let value: Secret = make(); if (true) { let value: struct { hidden: int; } = { hidden: 3 }; print(value.hidden); } }\nfn main() { first(); second(); nested(); }\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let compiled = project.compose(Target::Main).unwrap();
        assert!(kakoi_core::check_all(compiled.source.as_bytes()).is_ok());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn canonical_module_names_are_injective_and_diagnostics_map_to_original_source() {
        let root = temp_dir("canonical-modules");
        write_project(&root, "app");
        fs::create_dir_all(root.join("src/a")).unwrap();
        for path in ["src/lib.koi", "src/root.koi", "src/a_b.koi", "src/a/b.koi"] {
            fs::write(root.join(path), "pub type Thing is int;\n").unwrap();
        }
        let main = "use app::Thing as PackageThing;\nuse app::root::Thing as RootThing;\nuse app::a_b::Thing as FlatThing;\nuse app::a::b::Thing as NestedThing;\nfn main() { let a: PackageThing = 1; let b: RootThing = 2; let c: FlatThing = 3; let d: NestedThing = 4; print(a, b, c, d); }\n";
        fs::write(root.join("src/main.koi"), main).unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let compiled = project.compose(Target::Main).unwrap();
        assert!(kakoi_core::check_all(compiled.source.as_bytes()).is_ok());

        let invalid = "use app::Thing;\nfn main() { let value: int = true; }\n";
        fs::write(root.join("src/main.koi"), invalid).unwrap();
        let compiled = project.compose(Target::Main).unwrap();
        let error = kakoi_core::check_all(compiled.source.as_bytes())
            .unwrap_err()
            .remove(0);
        let unit = compiled
            .units
            .iter()
            .find(|unit| unit.module == "main")
            .unwrap();
        let localized = unit.localize(error.span);
        assert_eq!(&unit.source[localized.0..localized.1], "value");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn project_lexical_errors_keep_the_core_code_and_phase() {
        let root = temp_dir("lexical-diagnostic");
        write_project(&root, "app");
        fs::write(root.join("src/main.koi"), "fn main() { print(\"bad); }\n").unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let error = project.compose(Target::Main).unwrap_err();
        assert_eq!(error.code, Some("InvalidToken"));
        assert_eq!(error.phase, Some(1));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn project_check_discovers_integration_tests_and_test_helpers() {
        let root = temp_dir("integration-tests");
        write_project(&root, "app");
        fs::write(
            root.join("src/lib.koi"),
            "use app::other::value;\npub fn add(a: int, b: int) -> int { return a + b + value(); }\ntest fn same_name() { assert_eq(add(2, 2), 4); }\n",
        )
        .unwrap();
        fs::write(
            root.join("src/other.koi"),
            "pub fn value() -> int { return 0; }\ntest fn same_name() { assert_eq(value(), 0); }\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("tests/nested")).unwrap();
        fs::write(
            root.join("tests/helper.koi"),
            "pub fn expected() -> int { return 4; }\n",
        )
        .unwrap();
        fs::write(
            root.join("tests/nested/addition.koi"),
            "use app::add;\nuse app::tests::helper::expected;\ntest fn addition() { assert_eq(add(2, 2), expected()); }\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let targets = project.check_targets().unwrap();
        assert!(
            targets
                .iter()
                .any(|target| matches!(target, Target::Test(name) if name == "helper"))
        );
        assert!(
            targets
                .iter()
                .any(|target| matches!(target, Target::Test(name) if name == "nested::addition"))
        );
        for target in targets {
            let compiled = project.compose_for_check(target).unwrap();
            if compiled
                .units
                .iter()
                .any(|unit| unit.module.starts_with("tests::"))
            {
                kakoi_core::validate_declarations(compiled.source.as_bytes()).unwrap();
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn standard_targets_reject_reserved_test_paths_and_artifact_collisions() {
        let root = temp_dir("reserved-targets");
        write_project(&root, "app");
        fs::write(root.join("src/tests.koi"), "pub fn helper() {}\n").unwrap();
        assert!(
            Project::load(&root.join("Kakoi.toml"))
                .unwrap_err()
                .message
                .contains("reserved")
        );

        fs::remove_file(root.join("src/tests.koi")).unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        fs::write(root.join("src/main.koi"), "fn main() {}\n").unwrap();
        fs::create_dir(root.join("src/bin")).unwrap();
        fs::write(root.join("src/bin/app.koi"), "fn main() {}\n").unwrap();
        let error = project.standard_targets().unwrap_err();
        assert!(
            error
                .message
                .contains("conflicts with the default executable")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn every_source_path_uses_module_name_syntax() {
        for relative in ["src/Bad.koi", "src/bad-dir/value.koi", "tests/Bad.koi"] {
            let root = temp_dir("invalid-source-path");
            write_project(&root, "app");
            let path = root.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "fn unused() {}\n").unwrap();
            let error = Project::load(&root.join("Kakoi.toml")).unwrap_err();
            assert!(
                error.message.contains("lowercase package-name syntax"),
                "{relative}: {error:?}"
            );
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn executable_packages_require_the_default_main_target() {
        let root = temp_dir("required-main");
        write_project(&root, "app");
        fs::create_dir_all(root.join("src/bin")).unwrap();
        fs::write(root.join("src/bin/tool.koi"), "fn main() {}\n").unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let error = project.standard_targets().unwrap_err();
        assert!(error.message.contains("src/main.koi is required"));

        fs::write(
            root.join("src/lib.koi"),
            "pub fn value() -> int { return 1; }\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        assert!(
            project
                .standard_targets()
                .unwrap_err()
                .message
                .contains("src/main.koi is required")
        );

        fs::remove_file(root.join("src/bin/tool.koi")).unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        assert_eq!(project.standard_targets().unwrap().len(), 1);
        assert!(
            project
                .require_run_target(&Target::Main)
                .unwrap_err()
                .message
                .contains("no default executable target")
        );
        assert!(
            project
                .require_run_target(&Target::Bin("missing".to_owned()))
                .unwrap_err()
                .message
                .contains("requested executable target 'missing'")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn project_sources_reject_hard_links_and_build_directories_reject_symlinks() {
        use std::os::unix::fs::symlink;

        let root = temp_dir("project-identities");
        write_project(&root, "app");
        fs::write(
            root.join("src/lib.koi"),
            "pub fn value() -> int { return 1; }\n",
        )
        .unwrap();
        fs::hard_link(root.join("src/lib.koi"), root.join("src/other.koi")).unwrap();
        fs::write(
            root.join("src/main.koi"),
            "use app::value;\nuse app::other::value as other_value;\nfn main() { print(value(), other_value()); }\n",
        )
        .unwrap();
        let error = Project::load(&root.join("Kakoi.toml")).unwrap_err();
        assert!(
            error.message.contains("one physical source file"),
            "{error:?}"
        );

        fs::remove_file(root.join("src/other.koi")).unwrap();
        fs::write(root.join("src/main.koi"), "fn main() {}\n").unwrap();
        fs::create_dir(root.join("src/bin")).unwrap();
        fs::hard_link(root.join("src/main.koi"), root.join("src/bin/tool.koi")).unwrap();
        let error = Project::load(&root.join("Kakoi.toml")).unwrap_err();
        assert!(error.message.contains("one physical source file"));
        fs::remove_file(root.join("src/bin/tool.koi")).unwrap();
        fs::remove_dir(root.join("src/bin")).unwrap();

        let project = Project::load(&root.join("Kakoi.toml")).unwrap();

        let outside = root.join("outside");
        fs::create_dir(&outside).unwrap();
        symlink(&outside, root.join("target")).unwrap();
        let options = ProjectOptions {
            command: ProjectCommand::Build,
            manifest: None,
            bin: None,
            interpret: false,
            seed: None,
            optimization: kakoi_llvm::Optimization::O0,
        };
        let error = compile_target(&project, Target::Main, &options, true, false).unwrap_err();
        assert!(error.1 == crate::diagnostics::REPORTED_ERROR);
        assert!(fs::read_dir(&outside).unwrap().next().is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn library_build_records_reusable_project_state() {
        let root = temp_dir("library-build-state");
        write_project(&root, "library");
        fs::write(
            root.join("src/lib.koi"),
            "pub fn answer() -> int { return 42; }\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let options = ProjectOptions {
            command: ProjectCommand::Build,
            manifest: None,
            bin: None,
            interpret: false,
            seed: None,
            optimization: kakoi_llvm::Optimization::O0,
        };

        assert!(
            compile_target(&project, Target::Library, &options, true, false)
                .unwrap()
                .is_none()
        );
        let fingerprint = root.join("target/.kakoi/library.fingerprint");
        let cached_source = root.join("target/.kakoi/library.source");
        let first = fs::read_to_string(&fingerprint).unwrap();
        assert!(first.contains("0.4.0"));
        assert!(
            fs::read_to_string(&cached_source)
                .unwrap()
                .contains("answer")
        );

        fs::write(
            root.join("src/lib.koi"),
            "pub fn answer() -> int { return 43; }\n",
        )
        .unwrap();
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        compile_target(&project, Target::Library, &options, true, false).unwrap();
        assert_ne!(first, fs::read_to_string(fingerprint).unwrap());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn executable_cache_state_rejects_changed_or_shared_artifacts() {
        let root = temp_dir("executable-cache-state");
        let artifact = root.join("app");
        fs::write(&artifact, b"first").unwrap();
        let first = executable_cache_state(&artifact, "inputs")
            .unwrap()
            .unwrap();
        fs::write(&artifact, b"second").unwrap();
        assert_ne!(
            first,
            executable_cache_state(&artifact, "inputs")
                .unwrap()
                .unwrap()
        );
        fs::hard_link(&artifact, root.join("replacement")).unwrap();
        assert!(
            executable_cache_state(&artifact, "inputs")
                .unwrap()
                .is_none()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn scaffolding_preserves_dangling_symlinks_and_rejects_symlinked_parents() {
        use std::os::unix::fs::symlink;

        let root = temp_dir("scaffold-dangling-symlink");
        let dangling = root.join("missing-manifest");
        symlink(&dangling, root.join("Kakoi.toml")).unwrap();
        let error = scaffold(Scaffold {
            directory: root.clone(),
            name: Some("app".to_owned()),
            library: false,
            initialize: true,
        })
        .unwrap_err();
        assert!(error.message.contains("refusing to overwrite"));
        assert!(
            fs::symlink_metadata(root.join("Kakoi.toml"))
                .unwrap()
                .file_type()
                .is_symlink()
        );

        fs::remove_file(root.join("Kakoi.toml")).unwrap();
        let outside = temp_dir("scaffold-symlink-parent-outside");
        symlink(&outside, root.join("src")).unwrap();
        let error = scaffold(Scaffold {
            directory: root.clone(),
            name: Some("app".to_owned()),
            library: false,
            initialize: true,
        })
        .unwrap_err();
        assert!(error.message.contains("symlink parent"));
        assert!(fs::read_dir(&outside).unwrap().next().is_none());
        fs::remove_dir_all(root).unwrap();
        fs::remove_dir_all(outside).unwrap();
    }

    #[test]
    fn project_optimization_options_are_rejected_when_they_would_be_ignored() {
        for args in [
            vec![OsString::from("check"), OsString::from("-O3")],
            vec![OsString::from("clean"), OsString::from("-O1")],
            vec![
                OsString::from("run"),
                OsString::from("--interpret"),
                OsString::from("-O2"),
            ],
        ] {
            assert!(parse_project_command(&args).unwrap().is_err(), "{args:?}");
        }
        assert!(
            parse_project_command(&[OsString::from("build"), OsString::from("-O3")])
                .unwrap()
                .is_ok()
        );
    }
}
