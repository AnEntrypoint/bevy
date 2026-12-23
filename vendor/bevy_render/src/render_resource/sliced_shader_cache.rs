use alloc::{borrow::Cow, collections::BTreeMap, sync::Arc};
use bevy_asset::AssetId;
use bevy_log::warn;
use bevy_platform::collections::{HashMap, HashSet};
use bevy_shader::{
    CachedPipelineId, Shader, ShaderCacheError, ShaderCacheSource, ShaderDefVal, ShaderImport,
    Source, ValidateShader,
};
use core::future::Future;
use std::sync::{Mutex, PoisonError};
use wesl::{
    error::{ImportError, ResolveError},
    mangler::EscapeMangler,
    pass::{self, CompileResult, CompilerDriver, Features, Module, UsedItems},
    syntax::{GlobalDeclaration, Ident, ModulePath, PathOrigin, TranslationUnit, Visibility},
    Resolver,
};

const CONSTANTS: &str = "constants";

type LoadModule<M, D> = fn(&D, ShaderCacheSource, &ValidateShader) -> Result<M, ShaderCacheError>;

#[derive(Clone, Default)]
struct Library {
    paths: HashMap<ModulePath, AssetId<Shader>>,
    shaders: HashMap<AssetId<Shader>, Arc<Shader>>,
}

struct ParsedModule {
    shader: Arc<Shader>,
    syntax: TranslationUnit,
}

type ParsedModules = Arc<Mutex<HashMap<AssetId<Shader>, Arc<ParsedModule>>>>;

struct ShaderData<M> {
    pipelines: HashSet<CachedPipelineId>,
    modules: HashMap<Box<[ShaderDefVal]>, Arc<M>>,
    resolved_imports: HashMap<ShaderImport, AssetId<Shader>>,
    dependents: HashSet<AssetId<Shader>>,
}

impl<M> Default for ShaderData<M> {
    fn default() -> Self {
        Self {
            pipelines: HashSet::default(),
            modules: HashMap::default(),
            resolved_imports: HashMap::default(),
            dependents: HashSet::default(),
        }
    }
}

pub struct SlicedShaderCache<M, D> {
    device: D,
    load_module: LoadModule<M, D>,
    data: HashMap<AssetId<Shader>, ShaderData<M>>,
    library: Arc<Library>,
    parsed: ParsedModules,
    import_path_shaders: HashMap<ShaderImport, AssetId<Shader>>,
    waiting_on_import: HashMap<ShaderImport, Vec<AssetId<Shader>>>,
    missing_import_logged: HashSet<AssetId<Shader>>,
}

pub enum ShaderLookup<M> {
    Ready(Arc<M>),
    Compose(Box<ShaderJob>),
}

pub struct ShaderJob {
    id: AssetId<Shader>,
    defs: Box<[ShaderDefVal]>,
    shader: Arc<Shader>,
    path: ModulePath,
    features: Features,
    constants: String,
    library: Arc<Library>,
    parsed: ParsedModules,
}

pub struct ComposedShader {
    wgsl: String,
    used: Vec<(AssetId<Shader>, Arc<Shader>)>,
}

fn module_path(import: &ShaderImport) -> Option<ModulePath> {
    match import {
        ShaderImport::Custom(name) => {
            let mut segments = name.split("::");
            let package = segments.next().filter(|segment| !segment.is_empty())?;
            let components = segments
                .map(|segment| (!segment.is_empty()).then(|| segment.to_owned()))
                .collect::<Option<Vec<_>>>()?;
            Some(ModulePath {
                origin: PathOrigin::Package(package.to_owned()),
                components,
            })
        }
        ShaderImport::AssetPath(path) => {
            let components: Vec<String> = path
                .split('/')
                .filter(|component| !component.is_empty())
                .map(str::to_owned)
                .collect();
            (!components.is_empty()).then_some(ModulePath {
                origin: PathOrigin::Absolute,
                components,
            })
        }
    }
}

fn canonical(path: &ModulePath) -> ModulePath {
    match &path.origin {
        PathOrigin::Package(package) if package.contains('/') => ModulePath {
            origin: PathOrigin::Package(package.rsplit('/').next().unwrap_or(package).to_owned()),
            components: path.components.clone(),
        },
        _ => path.clone(),
    }
}

fn is_constants(path: &ModulePath) -> bool {
    path.components.is_empty() && matches!(&path.origin, PathOrigin::Package(package) if package == CONSTANTS)
}

fn is_module_not_found(error: &wesl::Error) -> bool {
    match error {
        wesl::Error::ResolveError(ResolveError::ModuleNotFound(..))
        | wesl::Error::ImportError(ImportError::ResolveError(ResolveError::ModuleNotFound(..))) => true,
        wesl::Error::Error(diagnostic) => is_module_not_found(&diagnostic.error),
        _ => false,
    }
}

fn give_own_names(module: &mut TranslationUnit) {
    for declaration in &mut module.global_declarations {
        let ident = match declaration.node_mut() {
            GlobalDeclaration::Declaration(held) => &mut held.ident,
            GlobalDeclaration::TypeAlias(held) => &mut held.ident,
            GlobalDeclaration::Struct(held) => &mut held.ident,
            GlobalDeclaration::Function(held) => &mut held.ident,
            _ => continue,
        };
        let name = ident.name().clone();
        *ident = Ident::new(name);
    }
}

struct Names<'a> {
    library: &'a Library,
    constants: &'a str,
}

impl Names<'_> {
    fn find(&self, path: &ModulePath) -> Result<(AssetId<Shader>, &Arc<Shader>), ResolveError> {
        let missing = |why: &str| ResolveError::ModuleNotFound(path.clone(), why.to_owned());
        let id = self.library.paths.get(path).ok_or_else(|| missing("no shader registered for this module path"))?;
        let shader = self.library.shaders.get(id).ok_or_else(|| missing("shader asset not loaded"))?;
        Ok((*id, shader))
    }
}

impl Resolver for Names<'_> {
    fn resolve_source(&self, path: &ModulePath) -> Result<Cow<'_, str>, ResolveError> {
        let path = canonical(path);
        if is_constants(&path) {
            return Ok(Cow::Borrowed(self.constants));
        }
        self.find(&path).map(|(_, shader)| Cow::Borrowed(shader.source.as_str()))
    }

    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        canonical(path)
    }

    fn display_name(&self, path: &ModulePath) -> Option<String> {
        self.find(&canonical(path)).ok().map(|(_, shader)| shader.path.clone())
    }
}

struct SlicedDriver<'a, R> {
    job: &'a ShaderJob,
    rest: &'a R,
}

impl<R> SlicedDriver<'_, R> {
    fn names(&self) -> Names<'_> {
        Names { library: &self.job.library, constants: &self.job.constants }
    }

    fn parsed(&self, path: &ModulePath) -> Result<Arc<ParsedModule>, wesl::Error> {
        let path = canonical(path);
        let names = self.names();
        if is_constants(&path) {
            return Ok(Arc::new(ParsedModule { shader: self.job.shader.clone(), syntax: pass::load_module(&path, &names)? }));
        }
        let (id, shader) = names.find(&path)?;
        let held = self.job.parsed.lock().unwrap_or_else(PoisonError::into_inner).get(&id).cloned();
        if let Some(held) = held.filter(|held| Arc::ptr_eq(&held.shader, shader)) {
            return Ok(held);
        }
        let module = Arc::new(ParsedModule { shader: shader.clone(), syntax: pass::load_module(&path, &names)? });
        self.job.parsed.lock().unwrap_or_else(PoisonError::into_inner).insert(id, module.clone());
        Ok(module)
    }

    fn own(&self, parsed: &ParsedModule) -> Result<TranslationUnit, wesl::Error> {
        let mut module = parsed.syntax.clone();
        pass::condcomp(&mut module, &self.job.features)?;
        give_own_names(&mut module);
        pass::retarget_idents(&mut module);
        Ok(module)
    }
}

impl<F: Future<Output = ()>, R: Fn() -> F> CompilerDriver for SlicedDriver<'_, R> {
    fn main_path(&self) -> &ModulePath {
        &self.job.path
    }

    fn canonical_path(&self, path: &ModulePath) -> ModulePath {
        canonical(path)
    }

    fn module_usage_analysis(&self, module: &Module, already_used: &mut UsedItems, to_analyze: &mut UsedItems) -> Result<(), wesl::Error> {
        pass::module_usage_analysis(module, already_used, to_analyze, true)?;
        Ok(())
    }

    fn usage_analysis(&self, module: &Module, name: &str, least: Visibility, already_used: &mut UsedItems, to_analyze: &mut UsedItems) -> Result<(), wesl::Error> {
        pass::usage_analysis(module, name, least, already_used, to_analyze, true)?;
        Ok(())
    }

    fn load_module(&mut self, path: &ModulePath) -> Result<TranslationUnit, wesl::Error> {
        self.own(&*self.parsed(path)?)
    }

    async fn load_module_async(&mut self, path: &ModulePath) -> Result<TranslationUnit, wesl::Error> {
        let parsed = self.parsed(path)?;
        (self.rest)().await;
        let module = self.own(&parsed)?;
        (self.rest)().await;
        Ok(module)
    }

    fn link(&self, modules: &mut Vec<Module>, used: &UsedItems) -> Result<TranslationUnit, wesl::Error> {
        pass::retarget_modules(modules, used, &self.names());
        for module in modules.iter_mut().filter(|module| module.path != self.job.path) {
            pass::mangle(&mut module.syntax, &module.path, &EscapeMangler);
        }
        Ok(pass::link(modules, Some(used)))
    }
}

impl ShaderJob {
    pub fn compose(&self) -> Result<ComposedShader, wesl::Error> {
        let rest = || core::future::ready(());
        let mut driver = SlicedDriver { job: self, rest: &rest };
        CompilerDriver::compile(&mut driver).map(|made| self.composed(made))
    }

    pub async fn compose_in_slices<F: Future<Output = ()>>(&self, rest: &impl Fn() -> F) -> Result<ComposedShader, wesl::Error> {
        let mut driver = SlicedDriver { job: self, rest };
        let made = CompilerDriver::compile_async(&mut driver).await?;
        rest().await;
        let composed = self.composed(made);
        rest().await;
        Ok(composed)
    }

    fn composed(&self, made: CompileResult) -> ComposedShader {
        let used = made
            .modules
            .iter()
            .filter_map(|module| self.library.paths.get(&canonical(&module.path)))
            .filter_map(|id| self.library.shaders.get(id).map(|shader| (*id, shader.clone())))
            .collect();
        ComposedShader { wgsl: made.syntax.to_string(), used }
    }
}

impl<M, D> SlicedShaderCache<M, D> {
    pub fn new(device: D, load_module: LoadModule<M, D>) -> Self {
        Self {
            device,
            load_module,
            data: HashMap::default(),
            library: Arc::default(),
            parsed: Arc::default(),
            import_path_shaders: HashMap::default(),
            waiting_on_import: HashMap::default(),
            missing_import_logged: HashSet::default(),
        }
    }

    pub fn get(&mut self, pipeline: CachedPipelineId, id: AssetId<Shader>, defs: &[ShaderDefVal]) -> Result<Arc<M>, ShaderCacheError> {
        match self.look_up(pipeline, id, defs)? {
            ShaderLookup::Ready(module) => Ok(module),
            ShaderLookup::Compose(job) => {
                let composed = job.compose();
                self.settle(pipeline, &job, composed)
            }
        }
    }

    pub fn look_up(&mut self, pipeline: CachedPipelineId, id: AssetId<Shader>, defs: &[ShaderDefVal]) -> Result<ShaderLookup<M>, ShaderCacheError> {
        let shader = self.library.shaders.get(&id).cloned().ok_or(ShaderCacheError::ShaderNotLoaded(id))?;
        let data = self.data.entry(id).or_default();
        if !matches!(shader.source, Source::Wesl(_)) {
            let wanted = shader.imports.iter().filter(|import| matches!(import, ShaderImport::AssetPath(_))).count();
            let resolved = data.resolved_imports.keys().filter(|import| matches!(import, ShaderImport::AssetPath(_))).count();
            if wanted != resolved {
                return Err(ShaderCacheError::ShaderImportNotYetAvailable);
            }
        }
        data.pipelines.insert(pipeline);
        if let Some(module) = data.modules.get(defs) {
            return Ok(ShaderLookup::Ready(module.clone()));
        }
        let source = match &shader.source {
            Source::SpirV(words) => ShaderCacheSource::SpirV(words.as_ref()),
            Source::Wgsl(text) => ShaderCacheSource::Wgsl(text.to_string()),
            Source::Wesl(_) => return self.job(id, shader.clone(), defs).map(|job| ShaderLookup::Compose(Box::new(job))),
        };
        let module = Arc::new((self.load_module)(&self.device, source, &shader.validate_shader)?);
        data.modules.insert(defs.into(), module.clone());
        Ok(ShaderLookup::Ready(module))
    }

    pub fn settle(&mut self, pipeline: CachedPipelineId, job: &ShaderJob, composed: Result<ComposedShader, wesl::Error>) -> Result<Arc<M>, ShaderCacheError> {
        if !self.is_current(job.id, &job.shader) {
            return Err(ShaderCacheError::ShaderImportNotYetAvailable);
        }
        let composed = composed.map_err(|error| self.refusal(job, error))?;
        if !composed.used.iter().all(|(id, shader)| self.is_current(*id, shader)) {
            return Err(ShaderCacheError::ShaderImportNotYetAvailable);
        }
        let data = self.data.entry(job.id).or_default();
        data.pipelines.insert(pipeline);
        if let Some(module) = data.modules.get(&job.defs) {
            return Ok(module.clone());
        }
        let module = Arc::new((self.load_module)(&self.device, ShaderCacheSource::Wgsl(composed.wgsl), &job.shader.validate_shader)?);
        data.modules.insert(job.defs.clone(), module.clone());
        for (used, _) in composed.used.iter().filter(|(used, _)| *used != job.id) {
            self.data.entry(*used).or_default().dependents.insert(job.id);
        }
        Ok(module)
    }

    pub fn parsed_modules(&self) -> usize {
        self.parsed.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    fn is_current(&self, id: AssetId<Shader>, shader: &Arc<Shader>) -> bool {
        self.library.shaders.get(&id).is_some_and(|held| Arc::ptr_eq(held, shader))
    }

    fn refusal(&mut self, job: &ShaderJob, error: wesl::Error) -> ShaderCacheError {
        let missing = is_module_not_found(&error);
        let text = error.diagnostic().render_plain();
        if !missing {
            return ShaderCacheError::ProcessShaderError(text);
        }
        if self.missing_import_logged.insert(job.id) {
            warn!("Shader `{}` has an unresolved import:\n{text}", job.shader.path);
        }
        ShaderCacheError::ShaderImportNotYetAvailable
    }

    fn job(&self, id: AssetId<Shader>, shader: Arc<Shader>, defs: &[ShaderDefVal]) -> Result<ShaderJob, ShaderCacheError> {
        let path = module_path(&shader.import_path).ok_or_else(|| {
            ShaderCacheError::ProcessShaderError(format!("Wesl shader `{}` has a malformed import path `{:?}`", shader.path, shader.import_path))
        })?;
        let mut reached = HashSet::<AssetId<Shader>>::default();
        let mut to_visit = vec![id];
        let mut features = Features::default();
        let mut constants = BTreeMap::new();
        let mut take = |def: &ShaderDefVal| {
            let (name, flag, value) = match def {
                ShaderDefVal::Bool(name, value) => (name, *value, None),
                ShaderDefVal::Int(name, value) => (name, true, Some(value.to_string())),
                ShaderDefVal::UInt(name, value) => (name, true, Some(value.to_string())),
            };
            features.flags.insert(name.to_string(), flag.into());
            if let Some(value) = value {
                constants.insert(name.to_string(), value);
            }
        };
        while let Some(at) = to_visit.pop() {
            if !reached.insert(at) {
                continue;
            }
            let Some(held) = self.library.shaders.get(&at) else {
                continue;
            };
            if at != id {
                held.shader_defs.iter().for_each(&mut take);
            }
            to_visit.extend(held.imports.iter().filter_map(|import| self.import_path_shaders.get(import)));
        }
        defs.iter().chain(shader.shader_defs.iter()).for_each(&mut take);
        Ok(ShaderJob {
            id,
            defs: defs.into(),
            path,
            features,
            constants: constants.iter().map(|(name, value)| format!("const {name} = {value};\n")).collect(),
            library: self.library.clone(),
            parsed: self.parsed.clone(),
            shader,
        })
    }

    fn clear(&mut self, id: AssetId<Shader>) -> Vec<CachedPipelineId> {
        let mut to_clear = vec![id];
        let mut visited = HashSet::<AssetId<Shader>>::default();
        let mut pipelines = Vec::new();
        while let Some(at) = to_clear.pop() {
            if !visited.insert(at) {
                continue;
            }
            if let Some(data) = self.data.get_mut(&at) {
                data.modules.clear();
                pipelines.extend(data.pipelines.iter().copied());
                to_clear.extend(data.dependents.iter().copied());
            }
        }
        pipelines
    }

    pub fn set_shader(&mut self, id: AssetId<Shader>, shader: Shader) -> Vec<CachedPipelineId> {
        self.missing_import_logged.clear();
        let mut pipelines = self.clear(id);
        let path = &shader.import_path;
        self.import_path_shaders.insert(path.clone(), id);
        for waiting in self.waiting_on_import.get_mut(path).into_iter().flat_map(|waiting| waiting.drain(..)) {
            self.data.entry(waiting).or_default().resolved_imports.insert(path.clone(), id);
            self.data.entry(id).or_default().dependents.insert(waiting);
        }
        for import in &shader.imports {
            if let Some(import_id) = self.import_path_shaders.get(import).copied() {
                self.data.entry(id).or_default().resolved_imports.insert(import.clone(), import_id);
                self.data.entry(import_id).or_default().dependents.insert(id);
            } else {
                self.waiting_on_import.entry(import.clone()).or_default().push(id);
            }
        }
        if let Source::Wesl(_) = shader.source {
            match module_path(&shader.import_path) {
                Some(module_path) => {
                    if let Some(existing) = self.library.paths.get(&module_path).copied().filter(|existing| *existing != id) {
                        warn!("Shader module path `{module_path}` was registered to a different shader, replacing with `{}`", shader.path);
                        pipelines.extend(self.clear(existing));
                    }
                    Arc::make_mut(&mut self.library).paths.insert(module_path, id);
                }
                None => warn!("Shader `{}` has a malformed import path `{:?}`", shader.path, shader.import_path),
            }
        }
        self.parsed.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
        Arc::make_mut(&mut self.library).shaders.insert(id, Arc::new(shader));
        pipelines
    }

    pub fn remove(&mut self, id: AssetId<Shader>) -> Vec<CachedPipelineId> {
        let pipelines = self.clear(id);
        self.parsed.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
        let library = Arc::make_mut(&mut self.library);
        if let Some(shader) = library.shaders.remove(&id) {
            if self.import_path_shaders.get(&shader.import_path) == Some(&id) {
                self.import_path_shaders.remove(&shader.import_path);
            }
            if let Some(path) = module_path(&shader.import_path).filter(|path| matches!(shader.source, Source::Wesl(_)) && library.paths.get(path) == Some(&id)) {
                library.paths.remove(&path);
            }
        }
        pipelines
    }
}
