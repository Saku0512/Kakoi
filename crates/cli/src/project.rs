use semver::Version;
use std::{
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
        graph.load_one(root, &mut active)?;
        Ok(graph)
    }

    fn load_one(&mut self, path: PathBuf, active: &mut Vec<PathBuf>) -> Result<(), ProjectError> {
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
            return Err(ProjectError::new(
                &path,
                None,
                format!("package dependency cycle: {}", names.join(" -> ")),
            ));
        }
        if self.packages.contains_key(&path) {
            return Ok(());
        }
        let source = fs::read_to_string(&path).map_err(|error| ProjectError::io(&path, error))?;
        let manifest = parse_manifest(path.clone(), &source)?;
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
            self.load_one(canonical.clone(), active)?;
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
        if !request.directory.is_dir() {
            return Err(ProjectError::new(
                &request.directory,
                None,
                "kakoi init requires an existing directory",
            ));
        }
        if let Some((relative, _)) = contents
            .iter()
            .find(|(relative, _)| request.directory.join(relative).exists())
        {
            return Err(ProjectError::new(
                request.directory.join(relative),
                None,
                format!("refusing to overwrite '{}'", relative.display()),
            ));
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
        for (relative, _) in &contents {
            let destination = request.directory.join(relative);
            if let Some(parent) = destination.parent() {
                if let Err(error) = fs::create_dir_all(parent) {
                    for path in created.into_iter().rev() {
                        let _ = fs::remove_file(path);
                    }
                    let _ = fs::remove_dir_all(&stage);
                    return Err(ProjectError::io(destination, error));
                }
            }
            if let Err(error) = fs::rename(stage.join(relative), &destination) {
                for path in created.into_iter().rev() {
                    let _ = fs::remove_file(path);
                }
                let _ = fs::remove_dir_all(&stage);
                return Err(ProjectError::io(destination, error));
            }
            created.push(destination);
        }
        let _ = fs::remove_dir_all(stage);
        return Ok(());
    }

    if request.directory.exists() {
        return Err(ProjectError::new(
            &request.directory,
            None,
            "kakoi new destination already exists",
        ));
    }
    let parent = request.directory.parent().unwrap_or(Path::new("."));
    let stage = parent.join(format!(".kakoi-new-{}", std::process::id()));
    if stage.exists() {
        return Err(ProjectError::new(
            stage,
            None,
            "temporary scaffold path already exists",
        ));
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
}

#[derive(Clone, Debug)]
struct ResolvedUse {
    binding: String,
    target: ModuleId,
    symbol: Option<String>,
}

#[derive(Clone, Debug)]
struct ModuleRecord {
    surface: Surface,
    imports: Vec<ResolvedUse>,
}

#[derive(Clone, Debug)]
pub(crate) enum Target {
    Main,
    Bin(String),
    Library,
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
}

impl CompiledProject {
    fn report(&self, errors: &[kakoi_core::Diagnostic], json: bool) {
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
            let start = unit.generated.start;
            localized.span.0 = localized
                .span
                .0
                .saturating_sub(start)
                .min(unit.source.len());
            localized.span.1 = localized
                .span
                .1
                .saturating_sub(start)
                .min(unit.source.len());
            localized.related.retain_mut(|related| {
                if !unit.generated.contains(&related.span.0) {
                    return false;
                }
                related.span.0 = related.span.0.saturating_sub(start).min(unit.source.len());
                related.span.1 = related.span.1.saturating_sub(start).min(unit.source.len());
                true
            });
            let _ = crate::diagnostics::report_project(
                &unit.file,
                unit.source.as_bytes(),
                &[localized],
                json,
                &unit.package,
                &unit.module,
            );
        }
    }
}

#[derive(Debug)]
pub(crate) struct Project {
    graph: PackageGraph,
}

impl Project {
    pub(crate) fn load(manifest: &Path) -> Result<Self, ProjectError> {
        PackageGraph::load(manifest).map(|graph| Self { graph })
    }

    fn root_manifest(&self) -> &Manifest {
        &self.graph.packages[&self.graph.root]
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

    fn target_surface(&self, target: &Target) -> Result<Surface, ProjectError> {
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
        };
        let path = root.join(relative);
        self.read_surface(manifest, module, path)
    }

    pub(crate) fn compose(&self, target: Target) -> Result<CompiledProject, ProjectError> {
        self.compose_mode(target, false)
    }

    fn compose_for_check(&self, target: Target) -> Result<CompiledProject, ProjectError> {
        self.compose_mode(target, true)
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
            return Err(ProjectError::new(
                &root.path,
                None,
                "the executable entry must be private 'fn main()'",
            ));
        }
        let root_id = root.id.clone();
        let mut surfaces = BTreeMap::new();
        surfaces.insert(root.id.clone(), root);
        let mut records = BTreeMap::new();
        let mut active = Vec::new();
        self.visit(&root_id, &mut surfaces, &mut records, &mut active)?;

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
                    let module = if record.surface.id.module.is_empty() {
                        "root".to_owned()
                    } else {
                        record.surface.id.module.replace("::", "_")
                    };
                    (
                        (record.surface.id.clone(), declaration.name.clone()),
                        format!(
                            "{prefix}{}_{}_{}",
                            record.surface.id.package, module, declaration.name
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
            let keep_main = id == root_id && !matches!(target, Target::Library);
            let rewritten = self.rewrite(record, &records, &canonical, keep_main, include_tests)?;
            let start = source.len();
            source.push_str(&rewritten);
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
                source: rewritten,
            });
        }
        Ok(CompiledProject { source, units })
    }

    pub(crate) fn standard_targets(&self) -> Result<Vec<Target>, ProjectError> {
        let manifest = self.root_manifest();
        let root = manifest.path.parent().expect("manifest parent");
        let mut targets = Vec::new();
        if root.join("src/lib.koi").exists() {
            targets.push(Target::Library);
        }
        if root.join("src/main.koi").exists() {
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
                names.push(name.to_owned());
            }
            names.sort();
            targets.extend(names.into_iter().map(Target::Bin));
        }
        if targets.is_empty() {
            return Err(ProjectError::new(
                &manifest.path,
                None,
                "project has no standard source target",
            ));
        }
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
            return Err(ProjectError::new(
                &surface.path,
                None,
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
            return Err(ProjectError::new(
                &from.path,
                Some(usage.span.clone()),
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
                    ProjectError::new(
                        &from.path,
                        Some(usage.span.clone()),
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
        let tail = &usage.path[1..];
        if tail.is_empty() {
            return Err(ProjectError::new(
                &from.path,
                Some(usage.span.clone()),
                "an import must name a module or declaration",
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
            return Err(ProjectError::new(
                &from.path,
                Some(usage.span.clone()),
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
            return Err(ProjectError::new(
                &from.path,
                Some(usage.span.clone()),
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
                ProjectError::new(
                    &from.path,
                    Some(usage.span.clone()),
                    format!("module '{}' does not export '{name}'", id.label()),
                )
            })?;
            if !declaration.public {
                return Err(ProjectError::new(
                    &from.path,
                    Some(usage.span.clone()),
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
        let root = manifest.path.parent().expect("manifest parent").join("src");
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
        let mut current = project_root.to_path_buf();
        for component in relative.components() {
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
        let tokens = kakoi_core::scan(source.as_bytes()).map_err(|error| {
            ProjectError::new(&path, Some(error.span.0..error.span.1), error.message)
        })?;
        let tokens = tokens
            .iter()
            .filter(|token| !matches!(token.kind, kakoi_core::Kind::Trivia | kakoi_core::Kind::End))
            .collect::<Vec<_>>();
        let mut uses = Vec::new();
        let mut declarations = BTreeMap::new();
        let mut public_spans = Vec::new();
        let mut test_spans = Vec::new();
        let mut depth = 0usize;
        let mut seen_declaration = false;
        let mut index = 0usize;
        while index < tokens.len() {
            let token = tokens[index];
            if depth == 0
                && token.raw == "test"
                && tokens.get(index + 1).is_some_and(|next| next.raw == "fn")
            {
                seen_declaration = true;
                let Some(open) =
                    (index + 2..tokens.len()).find(|&cursor| tokens[cursor].raw == "{")
                else {
                    return Err(ProjectError::new(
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
                    return Err(ProjectError::new(
                        &path,
                        Some(token.span.0..source.len()),
                        "unterminated test fn body",
                    ));
                }
                test_spans.push(token.span.0..tokens[cursor - 1].span.1);
                index = cursor;
                continue;
            }
            if depth == 0 && token.raw == "use" {
                if seen_declaration {
                    return Err(ProjectError::new(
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
                        return Err(ProjectError::new(
                            &path,
                            Some(start..source.len()),
                            "unterminated use declaration",
                        ));
                    };
                    if part.kind != kakoi_core::Kind::Word {
                        return Err(ProjectError::new(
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
                        return Err(ProjectError::new(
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
                    return Err(ProjectError::new(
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
                continue;
            }
            if depth == 0 {
                let (public, keyword_index) = if token.raw == "pub" {
                    public_spans.push(token.span.0..token.span.1);
                    (true, index + 1)
                } else {
                    (false, index)
                };
                if let Some(keyword) = tokens.get(keyword_index) {
                    if matches!(keyword.raw, "type" | "family" | "fn") {
                        seen_declaration = true;
                        let Some(name) = tokens
                            .get(keyword_index + 1)
                            .filter(|name| name.kind == kakoi_core::Kind::Word)
                        else {
                            return Err(ProjectError::new(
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
                            });
                    } else if public {
                        return Err(ProjectError::new(
                            &path,
                            Some(token.span.0..token.span.1),
                            "expected a declaration after 'pub'",
                        ));
                    }
                }
            }
            match token.raw {
                "{" | "(" | "[" => depth += 1,
                "}" | ")" | "]" => depth = depth.saturating_sub(1),
                _ => {}
            }
            index += 1;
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
                        && !public
                    {
                        private_fields.insert(tokens[field_index].raw.to_owned());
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
                    return Err(ProjectError::new(
                        &path,
                        Some(token.span.0..token.span.1),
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
        Ok(Surface {
            id,
            manifest: manifest.path.clone(),
            path,
            source,
            uses,
            declarations,
            public_spans,
            test_spans,
        })
    }

    fn rewrite(
        &self,
        record: &ModuleRecord,
        records: &BTreeMap<ModuleId, ModuleRecord>,
        canonical: &BTreeMap<(ModuleId, String), String>,
        keep_main: bool,
        include_tests: bool,
    ) -> Result<String, ProjectError> {
        let surface = &record.surface;
        if !keep_main && surface.declarations.contains_key("main") {
            return Err(ProjectError::new(
                &surface.path,
                None,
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
        let mut external_structs = BTreeMap::<String, (&BTreeSet<String>, String)>::new();
        for import in &record.imports {
            if let Some(symbol) = &import.symbol {
                if names.contains_key(&import.binding) {
                    return Err(ProjectError::new(
                        &surface.path,
                        None,
                        format!(
                            "import '{}' conflicts with a local declaration",
                            import.binding
                        ),
                    ));
                }
                names.insert(
                    import.binding.clone(),
                    canonical[&(import.target.clone(), symbol.clone())].clone(),
                );
                if let Some(fields) = records
                    .get(&import.target)
                    .and_then(|target| target.surface.declarations.get(symbol))
                    .and_then(|declaration| declaration.private_fields.as_ref())
                {
                    external_structs
                        .insert(import.binding.clone(), (fields, import.target.label()));
                }
            } else {
                module_aliases.insert(import.binding.clone(), import.target.clone());
            }
        }
        let tokens = kakoi_core::scan(surface.source.as_bytes()).map_err(|error| {
            ProjectError::new(
                &surface.path,
                Some(error.span.0..error.span.1),
                error.message,
            )
        })?;
        let tokens = tokens
            .iter()
            .filter(|token| !matches!(token.kind, kakoi_core::Kind::Trivia | kakoi_core::Kind::End))
            .collect::<Vec<_>>();
        let mut removed = surface
            .uses
            .iter()
            .map(|usage| usage.span.clone())
            .collect::<Vec<_>>();
        if !include_tests {
            removed.extend(surface.test_spans.iter().cloned());
        }
        let mut typed_values = BTreeMap::<String, (&BTreeSet<String>, String)>::new();
        for index in 1..tokens.len().saturating_sub(1) {
            if tokens[index].raw != ":" {
                continue;
            }
            let Some((fields, owner)) = external_structs.get(tokens[index + 1].raw) else {
                continue;
            };
            if tokens[index - 1].kind == kakoi_core::Kind::Word {
                typed_values.insert(tokens[index - 1].raw.to_owned(), (*fields, owner.clone()));
            }
            if !fields.is_empty()
                && tokens.get(index + 2).is_some_and(|token| token.raw == "=")
                && tokens.get(index + 3).is_some_and(|token| token.raw == "{")
            {
                return Err(ProjectError::new(
                    &surface.path,
                    Some(tokens[index + 1].span.0..tokens[index + 1].span.1),
                    format!(
                        "cannot construct an imported struct with private fields from '{owner}'"
                    ),
                ));
            }
        }
        for window in tokens.windows(3) {
            if window[1].raw != "." {
                continue;
            }
            let Some((fields, owner)) = typed_values.get(window[0].raw) else {
                continue;
            };
            if fields.contains(window[2].raw) {
                return Err(ProjectError::new(
                    &surface.path,
                    Some(window[2].span.0..window[2].span.1),
                    format!(
                        "private field '{}' belongs to module '{owner}'",
                        window[2].raw
                    ),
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
                let Some(member) = tokens
                    .get(index + 2)
                    .filter(|next| next.kind == kakoi_core::Kind::Word)
                else {
                    return Err(ProjectError::new(
                        &surface.path,
                        Some(token.span.0..token.span.1),
                        "expected a declaration after '::'",
                    ));
                };
                let target = module_aliases.get(token.raw).ok_or_else(|| {
                    ProjectError::new(
                        &surface.path,
                        Some(token.span.0..member.span.1),
                        "cross-file qualified access requires an explicit module use",
                    )
                })?;
                let declaration = canonical
                    .get(&(target.clone(), member.raw.to_owned()))
                    .ok_or_else(|| {
                        ProjectError::new(
                            &surface.path,
                            Some(member.span.0..member.span.1),
                            format!(
                                "module '{}' does not export '{}'",
                                target.label(),
                                member.raw
                            ),
                        )
                    })?;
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
                if !contextual_test
                    && !test_builtin
                    && let Some(replacement) = names.get(token.raw)
                {
                    edits.push((token.span.0..token.span.1, replacement.clone()));
                }
            }
            index += 1;
        }
        edits.sort_by_key(|(span, _)| (span.start, span.end));
        let mut output = String::new();
        let mut cursor = 0usize;
        for (span, replacement) in edits {
            if span.start < cursor {
                continue;
            }
            output.push_str(&surface.source[cursor..span.start]);
            output.push_str(&replacement);
            cursor = span.end;
        }
        output.push_str(&surface.source[cursor..]);
        Ok(output)
    }
}

impl Target {
    #[cfg(test)]
    pub(crate) fn name(&self) -> String {
        match self {
            Self::Library => "library".to_owned(),
            Self::Main => "app".to_owned(),
            Self::Bin(name) => name.clone(),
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

fn optimization_name(value: kakoi_llvm::Optimization) -> &'static str {
    match value {
        kakoi_llvm::Optimization::O0 => "O0",
        kakoi_llvm::Optimization::O1 => "O1",
        kakoi_llvm::Optimization::O2 => "O2",
        kakoi_llvm::Optimization::O3 => "O3",
    }
}

fn project_error(error: ProjectError) -> super::Error {
    let file = error
        .file
        .file_name()
        .unwrap_or(error.file.as_os_str())
        .to_string_lossy();
    let location = error.span.map_or(String::new(), |span| {
        format!("[bytes {}..{}]: ", span.start, span.end)
    });
    (1, format!("{file}: {location}{}", error.message))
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
    .map_err(project_error)?;
    if matches!(target, Target::Library) {
        if let Err(errors) = kakoi_core::validate_declarations(compiled.source.as_bytes()) {
            compiled.report(&errors, json);
            return Err((
                crate::diagnostics::status(errors[0].code),
                "project check failed".into(),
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
                "project check failed".into(),
            ));
        }
    };
    if !emit {
        return Ok(None);
    }
    let manifest = project.root_manifest();
    let root = manifest.path.parent().expect("manifest parent");
    let target_dir = root.join("target");
    let internal = target_dir.join(".kakoi");
    fs::create_dir_all(&internal)
        .map_err(|error| project_error(ProjectError::io(&internal, error)))?;
    let host = kakoi_llvm::Target::host().map_err(super::failed)?;
    let name = match &target {
        Target::Main => manifest.package.name.clone(),
        Target::Bin(name) => name.clone(),
        Target::Library => unreachable!(),
    };
    let artifact = target_dir.join(format!("{name}{}", host.executable_extension));
    let fingerprint = format!(
        "{}:{}:{}:{}:{}:{}:{}:{}",
        env!("CARGO_PKG_VERSION"),
        manifest.package.version,
        manifest.package.edition,
        host.triple,
        optimization_name(options.optimization),
        project.manifest_fingerprint().map_err(project_error)?,
        compiled.units.len(),
        kakoi_core::sampling::trace_fingerprint(compiled.source.as_bytes())
    );
    let fingerprint_path = internal.join(format!("{name}.fingerprint"));
    if artifact.is_file()
        && fs::read_to_string(&fingerprint_path).is_ok_and(|stored| stored == fingerprint)
    {
        return Ok(Some(artifact));
    }
    let temp = internal.join(format!("build-{name}-{}", std::process::id()));
    if temp.exists() {
        return Err((5, "project build directory already exists".into()));
    }
    fs::create_dir(&temp).map_err(super::failed)?;
    let result = kakoi_llvm::emit_with_trace(
        &program,
        kakoi_llvm::Emit::Exe,
        &temp,
        options.optimization,
        kakoi_core::sampling::trace_fingerprint(compiled.source.as_bytes()),
    )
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
    if had_previous {
        let _ = fs::remove_file(backup);
    }
    fs::write(&fingerprint_path, fingerprint).map_err(super::failed)?;
    let _ = fs::remove_dir_all(temp);
    Ok(Some(artifact))
}

pub(crate) fn execute_project(options: ProjectOptions, json: bool) -> Result<u8, super::Error> {
    let cwd = std::env::current_dir().map_err(super::failed)?;
    let manifest = discover_manifest(&cwd, options.manifest.clone()).map_err(project_error)?;
    if options.command == ProjectCommand::Clean {
        clean_project(&manifest).map_err(project_error)?;
        return Ok(0);
    }
    let project = Project::load(&manifest).map_err(project_error)?;
    if options.command == ProjectCommand::Run {
        let target = options.bin.clone().map_or(Target::Main, Target::Bin);
        let compiled = project.compose(target.clone()).map_err(project_error)?;
        if options.interpret {
            let program = kakoi_core::check_all(compiled.source.as_bytes()).map_err(|errors| {
                compiled.report(&errors, json);
                (
                    crate::diagnostics::status(errors[0].code),
                    "project check failed".into(),
                )
            })?;
            let mut choices = options.seed.map_or_else(
                kakoi_core::sampling::Choices::from_env,
                kakoi_core::sampling::Choices::seeded_from_env,
            );
            program
                .interpret_with(io::stdout().lock(), &mut choices)
                .map_err(kakoi_core::output_failure)?;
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
    for target in project.standard_targets().map_err(project_error)? {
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
            root.join("outer/inner/Kakoi.toml")
        );
        assert_eq!(
            discover_manifest(&nested, Some(root.join("outer/Kakoi.toml"))).unwrap(),
            root.join("outer/Kakoi.toml")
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
        let project = Project::load(&root.join("Kakoi.toml")).unwrap();
        let error = project.compose(Target::Main).unwrap_err();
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
}
