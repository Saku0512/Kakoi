use semver::Version;
use std::{
    collections::{BTreeMap, HashMap},
    fmt, fs, io,
    ops::Range,
    path::{Path, PathBuf},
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
}
