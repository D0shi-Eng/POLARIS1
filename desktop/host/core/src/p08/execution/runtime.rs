// بيئات التشغيل التي يعرفها الصندوق: PowerShell المدمج في ويندوز، ونسخة Python يملكها POLARIS.
//
// لماذا نسخة Python مملوكة وليست Python المستخدم مباشرةً: الصندوق يحتاج أن يمنح
// هوية العزل قراءة مجلد البيئة. منح ذلك على مجلد يملكه المستخدم تغيير في أذونات
// ملفاته؛ منحه على نسخة داخل مجلد بيانات POLARIS لا يمسّ شيئًا للمستخدم. والنسخة
// تُعدّ مرة واحدة بطلب صريح، وتُعلن مصدرها وإصدارها وحجمها. والتثبيت داخل مهمّة يذهب
// إلى `.polaris/site-packages` في مساحتها، فلا تتغيّر النسخة ولا Python النظام أبدًا.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// سقف نسخ البيئة: أي مصدر أكبر من هذا ليس «Python عاديًّا» ويُرفض.
pub const MAX_RUNTIME_BYTES: u64 = 3 * 1024 * 1024 * 1024;
pub const MAX_RUNTIME_FILES: usize = 150_000;

/// مجلدات تُتخطّى عند النسخ: وثائق وأدوات واختبارات المكتبة القياسية وواجهات رسومية.
const SKIPPED: [&str; 7] = ["Doc", "Tools", "tcl", "__pycache__", "test", "idlelib", "turtledemo"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PythonRuntime {
    pub home: PathBuf,
    pub executable: PathBuf,
    pub version: String,
}

/// ما تقدّمه المنصّة: مسار PowerShell، ومصدر Python المرشّح للنسخ.
#[derive(Debug, Clone, Default)]
pub struct RuntimeCatalog {
    pub powershell: Option<PathBuf>,
    /// مجلد Python الأساسي على الجهاز (المصدر). لا يُشغَّل منه شيء.
    pub python_source: Option<PathBuf>,
    /// المجلد الذي تُنسخ إليه البيئة داخل بيانات POLARIS.
    pub runtimes_root: Option<PathBuf>,
    /// DEF-35 (Node، 2026-11-17): مجلد Node.js على الجهاز (المصدر). لا يُشغَّل منه شيء؛ يُنسخ كما تُنسخ Python.
    pub node_source: Option<PathBuf>,
}

/// نسخة Node التي يملكها POLARIS. `npm_version` من حزمة npm المرافقة (لا يُشغَّل شيء لقراءته).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NodeRuntime {
    pub home: PathBuf,
    pub executable: PathBuf,
    pub npm_version: String,
}

/// اسم طبقة توافق Node داخل نسخة Node المملوكة.
pub const NODE_COMPAT_FILE: &str = "polaris-sandbox-compat.js";

/// DEF-35 (Node، قِيس 2026-11-17 في AppContainer الحقيقي): `fs.realpathSync` ومحمّل الوحدات وnpm يفحصون كل مجلد في المسار من
/// جذر القرص (`lstat('C:\')`)، وهوية الصندوق لا تملك قراءة الجذر ولا آباء المساحة، فينهار Node بـ `EPERM`. هذه الطبقة تُحمَّل
/// بـ `--require` (مع `--preserve-symlinks` حتى يُحمَّل ملفها نفسه بلا تتبّع)، ولا تفتح شيئًا: حين يُرفض فحص مجلدٍ هو أبٌ لمسار
/// مسموح (المساحة، ونسخة Node، والمجلد المؤقت) تعيد وصف مجلد المساحة نفسه بدل الخطأ، وتتبّع المسار الحقيقي يرجع إلى
/// `realpathSync.native` (يفتح الملف نفسه فقط). كل خطأ آخر، وكل مسار ليس أبًا، يبقى كما هو.
pub const NODE_COMPAT_JS: &str = r#"'use strict';
// POLARIS sandbox compatibility layer for Node (generated; do not edit).
const fs = require('fs');
const path = require('path');
if (process.env.POLARIS_EXECUTION === '1' && process.platform === 'win32') {
  const norm = (p) => {
    let r = path.resolve(String(p)).toLowerCase();
    while (r.length > 3 && (r.endsWith(path.sep) || r.endsWith('/'))) r = r.slice(0, -1);
    return r;
  };
  const roots = [process.env.POLARIS_WORKSPACE, path.dirname(process.execPath), process.env.TEMP, process.env.TMP].filter(Boolean).map(norm);
  const anchor = process.env.POLARIS_WORKSPACE || path.dirname(process.execPath);
  const isAncestor = (p) => {
    let r;
    try { r = norm(p instanceof URL ? p.pathname.replace(/^\//, '') : p); } catch (_) { return false; }
    const prefix = r.endsWith(path.sep) ? r : r + path.sep;
    return roots.some((root) => root !== r && root.startsWith(prefix));
  };
  const denied = (e) => e && (e.code === 'EPERM' || e.code === 'EACCES');
  const dirStats = () => fs.statSync(anchor);
  for (const name of ['lstatSync', 'statSync']) {
    const original = fs[name];
    fs[name] = function (p, options) {
      try { return original.call(fs, p, options); } catch (e) { if (denied(e) && isAncestor(p)) return dirStats(); throw e; }
    };
  }
  for (const name of ['lstat', 'stat']) {
    const original = fs[name];
    fs[name] = function (p, options, callback) {
      const cb = typeof options === 'function' ? options : callback;
      const opts = typeof options === 'function' ? undefined : options;
      return original.call(fs, p, opts, (e, st) => { if (denied(e) && isAncestor(p)) { try { return cb(null, dirStats()); } catch (x) { return cb(x); } } cb(e, st); });
    };
    const promised = fs.promises[name];
    fs.promises[name] = async function (p, options) {
      try { return await promised.call(fs.promises, p, options); } catch (e) { if (denied(e) && isAncestor(p)) return dirStats(); throw e; }
    };
  }
  const realSync = fs.realpathSync;
  const nativeSync = fs.realpathSync.native;
  const patchedSync = function (p, options) {
    try { return realSync.call(fs, p, options); } catch (e) { if (denied(e)) return nativeSync.call(fs, p, options); throw e; }
  };
  patchedSync.native = nativeSync;
  fs.realpathSync = patchedSync;
  const realAsync = fs.realpath;
  const nativeAsync = fs.realpath.native;
  const patchedAsync = function (p, options, callback) {
    const cb = typeof options === 'function' ? options : callback;
    const opts = typeof options === 'function' ? undefined : options;
    return realAsync.call(fs, p, opts, (e, resolved) => (denied(e) ? nativeAsync.call(fs, p, opts, cb) : cb(e, resolved)));
  };
  patchedAsync.native = nativeAsync;
  fs.realpath = patchedAsync;
  const realPromise = fs.promises.realpath;
  fs.promises.realpath = async function (p, options) {
    try { return await realPromise.call(fs.promises, p, options); } catch (e) { if (denied(e)) return nativeSync.call(fs, p, options); throw e; }
  };

  // Child processes. AppContainer cannot create the named pipes libuv makes for a child's stdio, and libuv retries that
  // forever, freezing the whole process. A child that needs pipes (the default 'pipe' stdio, 'overlapped', or an IPC
  // channel) fails at once with EPERM and a reason; 'inherit', 'ignore' and stream stdio start as before.
  const cp = require('child_process');
  const piped = (stdio, fork) => {
    if (fork) return true;
    if (stdio === undefined || stdio === null) return true;
    if (typeof stdio === 'string') return stdio === 'pipe' || stdio === 'overlapped';
    if (!Array.isArray(stdio)) return false;
    for (let i = 0; i < Math.max(3, stdio.length); i += 1) {
      const slot = stdio[i];
      if ((i < 3 && (slot === undefined || slot === null)) || slot === 'pipe' || slot === 'overlapped' || slot === 'ipc') return true;
    }
    return false;
  };
  const refusal = (file) => Object.assign(
    new Error('POLARIS sandbox: Windows does not let this sandbox create the pipes a child process needs, so ' + String(file) +
      ' cannot be started with piped output. Run the program directly as its own command, with output to the console. ' +
      'Tools that run a helper process (esbuild, Vite 7 or older) cannot build here; Vite 8 or later builds in-process.'),
    { code: 'EPERM', errno: -4048, syscall: 'spawn ' + String(file), path: String(file) });
  const optionsOf = (args, at) => {
    for (let i = at; i < args.length; i += 1) {
      if (args[i] && typeof args[i] === 'object' && !Array.isArray(args[i])) return args[i];
    }
    return {};
  };
  const failedChild = (file, callback) => {
    const child = new cp.ChildProcess();
    const error = refusal(file);
    process.nextTick(() => {
      if (typeof callback === 'function') callback(error, '', '');
      if (child.listenerCount('error') > 0) child.emit('error', error);
      child.emit('close', -4048, null);
    });
    return child;
  };
  // The low-level door every asynchronous child goes through, including code that reached child_process internals
  // without the exported functions (measured 2026-11-17: npm install froze in a native loop inside a mission).
  const proto = cp.ChildProcess.prototype;
  const lowSpawn = proto.spawn;
  proto.spawn = function (options) {
    const stdio = options && options.stdio;
    const list = Array.isArray(stdio) ? stdio : [stdio, stdio, stdio];
    const needs = list.some((s, i) => (i < 3 && (s === undefined || s === null)) || s === 'pipe' || s === 'overlapped' || s === 'ipc' || (s && typeof s === 'object' && (s.type === 'pipe' || s.type === 'overlapped' || s.type === 'ipc')));
    if (needs) throw refusal(options && options.file);
    return lowSpawn.call(this, options);
  };
  const original = { spawn: cp.spawn, exec: cp.exec, execFile: cp.execFile, fork: cp.fork, spawnSync: cp.spawnSync, execSync: cp.execSync, execFileSync: cp.execFileSync };
  cp.spawn = function (file, ...rest) { return piped(optionsOf(rest, 0).stdio, false) ? failedChild(file) : original.spawn.call(cp, file, ...rest); };
  cp.fork = function (file, ...rest) { return failedChild(file); };
  cp.exec = function (command, ...rest) {
    const callback = rest.find((a) => typeof a === 'function');
    return piped(optionsOf(rest, 0).stdio, false) ? failedChild(command, callback) : original.exec.call(cp, command, ...rest);
  };
  cp.execFile = function (file, ...rest) {
    const callback = rest.find((a) => typeof a === 'function');
    return piped(optionsOf(rest, 0).stdio, false) ? failedChild(file, callback) : original.execFile.call(cp, file, ...rest);
  };
  cp.spawnSync = function (file, ...rest) {
    if (!piped(optionsOf(rest, 0).stdio, false)) return original.spawnSync.call(cp, file, ...rest);
    const error = refusal(file);
    return { pid: 0, output: [null, Buffer.alloc(0), Buffer.alloc(0)], stdout: Buffer.alloc(0), stderr: Buffer.alloc(0), status: null, signal: null, error };
  };
  cp.execSync = function (command, ...rest) {
    if (!piped(optionsOf(rest, 0).stdio, false)) return original.execSync.call(cp, command, ...rest);
    throw refusal(command);
  };
  cp.execFileSync = function (file, ...rest) {
    if (!piped(optionsOf(rest, 0).stdio, false)) return original.execFileSync.call(cp, file, ...rest);
    throw refusal(file);
  };
}

// npm project confinement. npm takes as its project the nearest folder above the current one that holds package.json or
// node_modules, even outside the workspace (measured 2026-12-04: a stray package.json in the user's TEMP became the prefix).
// Inside a POLARIS run the search stops at the workspace root, and the result is passed as an explicit --prefix. An explicit
// --prefix or a global operation is left alone. This chooses the right project; it is not the security boundary: the
// AppContainer kernel policy refuses every write outside the workspace whatever prefix npm uses.
if (process.env.POLARIS_EXECUTION === '1' && process.env.POLARIS_WORKSPACE) {
  const cli = String(process.argv[1] || '');
  const args = process.argv.slice(2);
  const explicit = args.some((a) => a === '--prefix' || a.startsWith('--prefix=') || a === '-g' || a === '--global' || a.startsWith('--location'));
  if (/[\\/]npm[\\/]bin[\\/]np[mx]-cli\.js$/i.test(cli) && !explicit) {
    const key = (p) => path.resolve(p).replace(/[\\/]+$/, '').toLowerCase();
    const root = key(process.env.POLARIS_WORKSPACE);
    const start = path.resolve(process.cwd());
    if (key(start) === root || key(start).startsWith(root + path.sep)) {
      let project = start;
      for (let dir = start; ; dir = path.dirname(dir)) {
        if (fs.existsSync(path.join(dir, 'package.json')) || fs.existsSync(path.join(dir, 'node_modules'))) { project = dir; break; }
        if (key(dir) === root || path.dirname(dir) === dir) break;
      }
      process.argv.splice(2, 0, '--prefix', project);
    }
  }
}
"#;

/// يكتب طبقة توافق Node في نسخة Node إن غابت أو اختلفت.
fn install_node_compat(home: &Path) -> Result<(), String> {
    let target = home.join(NODE_COMPAT_FILE);
    if fs::read_to_string(&target).ok().as_deref() == Some(NODE_COMPAT_JS) {
        return Ok(());
    }
    fs::write(&target, NODE_COMPAT_JS).map_err(|e| e.to_string())
}

fn npm_version(home: &Path) -> String {
    fs::read_to_string(home.join("node_modules").join("npm").join("package.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(String::from))
        .unwrap_or_else(|| "unknown".into())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProvisionReport {
    pub source_label: String,
    pub files: usize,
    pub bytes: u64,
    pub version: String,
    pub reused: bool,
}

/// إصدار Python من اسم مكتبته (`python312.dll`) أو من ملف `pyvenv.cfg`/اسم المجلد.
fn detect_version(dir: &Path) -> Option<String> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if let Some(rest) = name.strip_prefix("python").and_then(|r| r.strip_suffix(".dll")) {
            if rest.len() >= 2 && rest.chars().all(|c| c.is_ascii_digit()) {
                return Some(format!("{}.{}", &rest[..1], &rest[1..]));
            }
        }
    }
    None
}

fn python_exe(dir: &Path) -> PathBuf {
    if dir.join("python.exe").is_file() {
        dir.join("python.exe")
    } else {
        dir.join("bin").join("python3")
    }
}

impl RuntimeCatalog {
    /// نسخة Python الجاهزة إن أُعدّت. لا يُنشئ شيئًا.
    pub fn python(&self) -> Option<PythonRuntime> {
        let root = self.runtimes_root.as_ref()?.join("python");
        let marker = root.join("POLARIS-RUNTIME.json");
        if !marker.is_file() {
            return None;
        }
        let exe = python_exe(&root);
        exe.is_file().then(|| PythonRuntime { version: detect_version(&root).unwrap_or_else(|| "unknown".into()), executable: exe, home: root })
    }

    /// هل يمكن أن تتوفّر Python الآن؟ جاهزة، أو موجودة على الجهاز فتُعدّ عند أول استعمال (DEF-35).
    pub fn python_preparable(&self) -> bool {
        self.python().is_some() || (self.runtimes_root.is_some() && self.python_source.as_deref().is_some_and(|s| python_exe(s).is_file()))
    }

    /// النسخة الجاهزة، أو إعدادها الآن من Python الجهاز (نسخ محلي داخل مجلد بيانات POLARIS، بلا شبكة) كما يفعل زر الإعدادات.
    /// يعيد النسخة وهل أُعدّت في هذا النداء. إعداد واحد في وقت واحد: نداءان متزامنان لا ينسخان مرتين.
    pub fn ensure_python(&self) -> Result<(PythonRuntime, bool), String> {
        static PREPARING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        if let Some(ready) = self.python() {
            return Ok((ready, false));
        }
        if self.python_source.is_none() {
            return Err("Python is not installed on this computer: the user can install Python 3 for Windows, then prepare it in Settings > Execution environment".into());
        }
        let _guard = PREPARING.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(ready) = self.python() {
            return Ok((ready, false));
        }
        self.provision_python()?;
        self.python().map(|ready| (ready, true)).ok_or_else(|| "Python was copied but its interpreter was not found".into())
    }

    /// نسخة Node الجاهزة إن أُعدّت. لا يُنشئ شيئًا.
    pub fn node(&self) -> Option<NodeRuntime> {
        let root = self.runtimes_root.as_ref()?.join("node");
        if !root.join("POLARIS-RUNTIME.json").is_file() {
            return None;
        }
        let exe = root.join("node.exe");
        exe.is_file().then(|| NodeRuntime { npm_version: npm_version(&root), executable: exe, home: root })
    }

    /// هل يمكن أن تتوفّر Node الآن؟ جاهزة، أو مثبّتة على الجهاز فتُعدّ عند أول استعمال.
    pub fn node_preparable(&self) -> bool {
        self.node().is_some() || (self.runtimes_root.is_some() && self.node_source.as_deref().is_some_and(|s| s.join("node.exe").is_file()))
    }

    /// النسخة الجاهزة، أو إعدادها الآن من Node الجهاز (نسخ محلي، بلا شبكة). يعيد النسخة وهل أُعدّت في هذا النداء.
    pub fn ensure_node(&self) -> Result<(NodeRuntime, bool), String> {
        static PREPARING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        if let Some(ready) = self.node() {
            install_node_compat(&ready.home)?;
            return Ok((ready, false));
        }
        let Some(source) = self.node_source.as_ref().filter(|s| s.join("node.exe").is_file()) else {
            return Err("Node.js is not installed on this computer: the user can install Node.js LTS for Windows, and POLARIS prepares it on first use".into());
        };
        let runtimes = self.runtimes_root.as_ref().ok_or("the runtimes folder is not configured")?;
        let _guard = PREPARING.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(ready) = self.node() {
            install_node_compat(&ready.home)?;
            return Ok((ready, false));
        }
        let target = runtimes.join("node");
        let staging = runtimes.join(format!(".node-staging-{}", crate::ids::new_uuid_v4()));
        fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
        let (mut files, mut bytes) = (0usize, 0u64);
        // حزم npm تُنسخ كاملة: لا تخطّي لمجلدات بأسمائها كما في Python (مجلد `test` قد يكون جزءًا من حزمة).
        if let Err(e) = copy_tree_skipping(source, &staging, &mut files, &mut bytes, &[]) {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
        install_node_compat(&staging)?;
        let manifest = serde_json::json!({ "source": label(source), "files": files, "bytes": bytes, "npm": npm_version(&staging) });
        fs::write(staging.join("POLARIS-RUNTIME.json"), manifest.to_string()).map_err(|e| e.to_string())?;
        if target.exists() {
            fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
        }
        fs::rename(&staging, &target).map_err(|e| e.to_string())?;
        self.node().map(|ready| (ready, true)).ok_or_else(|| "Node.js was copied but node.exe was not found".into())
    }

    /// يعدّ نسخة Python من المصدر. إعادة الإعداد مع نسخة قائمة لا تنسخ من جديد.
    pub fn provision_python(&self) -> Result<ProvisionReport, String> {
        let runtimes = self.runtimes_root.as_ref().ok_or("the runtimes folder is not configured")?;
        // نسخة أُعدّت سابقًا تبقى صالحة ولو غاب مصدرها بعد ذلك: لا نسخ من جديد. طبقة التوافق تُضاف إن نقصت (R-36).
        if let Some(existing) = self.python() {
            install_sandbox_compat(&existing.home)?;
            return Ok(ProvisionReport { source_label: self.python_source.as_deref().map(label).unwrap_or_else(|| "python".into()), files: 0, bytes: 0, version: existing.version, reused: true });
        }
        let source = self.python_source.as_ref().ok_or("a Python installation was not found on this computer")?;
        if !python_exe(source).is_file() {
            return Err("the Python source folder holds no interpreter".into());
        }
        let target = runtimes.join("python");
        let staging = runtimes.join(format!(".python-staging-{}", crate::ids::new_uuid_v4()));
        fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
        let mut files = 0usize;
        let mut bytes = 0u64;
        let copied = copy_tree(source, &staging, &mut files, &mut bytes);
        if let Err(e) = copied {
            let _ = fs::remove_dir_all(&staging);
            return Err(e);
        }
        install_sandbox_compat(&staging)?;
        let version = detect_version(&staging).unwrap_or_else(|| "unknown".into());
        let manifest = serde_json::json!({ "source": label(source), "files": files, "bytes": bytes, "version": version });
        fs::write(staging.join("POLARIS-RUNTIME.json"), manifest.to_string()).map_err(|e| e.to_string())?;
        if target.exists() {
            fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
        }
        fs::rename(&staging, &target).map_err(|e| e.to_string())?;
        Ok(ProvisionReport { source_label: label(source), files, bytes, version, reused: false })
    }
}

/// R-36 (قِيس 2026-10-14 على الصندوق الحقيقي بنموذج حقيقي، python-developer): `tempfile.mkdtemp` في Python 3.13 على ويندوز ينشئ
/// المجلد بـ`os.mkdir(..., 0o700)`، وهذا يضع عليه قائمة صلاحيات لا تمنح إلا المستخدم والمديرين والنظام (gh-118486). هوية
/// AppContainer ليست منهم، فيعجز الصندوق عن فتح المجلد الذي أنشأه للتو (`PermissionError: [WinError 5]`)، وتفشل كل شيفرة تستعمل
/// `tempfile`. الإصلاح في نسخة Python التي يملكها POLARIS: ملف `.pth` يحمّل وحدة صغيرة عند بدء كل عملية Python (ومنها العمليات
/// الفرعية)، وهي داخل صندوق POLARIS على ويندوز وحده تُسقط وضع 0o700 فيرث المجلد صلاحيات المساحة كما يرثها كل ملف آخر فيها.
/// خارج الصندوق (بلا `POLARIS_EXECUTION=1`) أو على غير ويندوز لا تغيّر شيئًا.
pub const SANDBOX_COMPAT_MODULE: &str = "polaris_sandbox_compat";
const SANDBOX_COMPAT_SOURCE: &str = r#"# POLARIS: sandbox compatibility, loaded by polaris_sandbox_compat.pth (R-36).
import os

if os.name == "nt" and os.environ.get("POLARIS_EXECUTION") == "1":
    _polaris_mkdir = os.mkdir

    def _mkdir(path, mode=0o777, *, dir_fd=None):
        # 0o700 on Windows sets an owner-only ACL that excludes the AppContainer identity; inherit the workspace ACL instead.
        if dir_fd is None:
            return _polaris_mkdir(path, 0o777)
        return _polaris_mkdir(path, 0o777, dir_fd=dir_fd)

    os.mkdir = _mkdir
"#;

/// يكتب طبقة التوافق في `Lib/site-packages` من نسخة Python (أو مجلد `site-packages` الذي يجده)، إن لم تكن مطابقة.
fn install_sandbox_compat(home: &Path) -> Result<(), String> {
    let site = [home.join("Lib").join("site-packages"), home.join("lib").join("site-packages")].into_iter().find(|p| p.is_dir()).unwrap_or_else(|| home.join("Lib").join("site-packages"));
    fs::create_dir_all(&site).map_err(|e| e.to_string())?;
    let module = site.join(format!("{SANDBOX_COMPAT_MODULE}.py"));
    if fs::read_to_string(&module).ok().as_deref() != Some(SANDBOX_COMPAT_SOURCE) {
        fs::write(&module, SANDBOX_COMPAT_SOURCE).map_err(|e| e.to_string())?;
    }
    let pth = site.join(format!("{SANDBOX_COMPAT_MODULE}.pth"));
    let line = format!("import {SANDBOX_COMPAT_MODULE}
");
    if fs::read_to_string(&pth).ok().as_deref() != Some(line.as_str()) {
        fs::write(&pth, line).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// وصف المصدر بلا مسار المستخدم الكامل: اسم المجلد الأخير وحده.
fn label(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "python".into())
}

fn copy_tree(from: &Path, to: &Path, files: &mut usize, bytes: &mut u64) -> Result<(), String> {
    copy_tree_skipping(from, to, files, bytes, &SKIPPED)
}

/// ينسخ شجرة متخطّيًا المجلدات المسمّاة في `skipped` وملفات `.pyc`.
fn copy_tree_skipping(from: &Path, to: &Path, files: &mut usize, bytes: &mut u64, skipped: &[&str]) -> Result<(), String> {
    for entry in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if skipped.iter().any(|s| name_str.eq_ignore_ascii_case(s)) || name_str.ends_with(".pyc") {
            continue;
        }
        let meta = fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
        // الروابط لا تُتبع: نسخة البيئة لا تمتدّ إلى ما خارج مجلد المصدر.
        if meta.file_type().is_symlink() {
            continue;
        }
        let dest = to.join(&name);
        if meta.is_dir() {
            fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            copy_tree_skipping(&entry.path(), &dest, files, bytes, skipped)?;
        } else if meta.is_file() {
            *files += 1;
            *bytes += meta.len();
            if *files > MAX_RUNTIME_FILES || *bytes > MAX_RUNTIME_BYTES {
                return Err("the Python source is larger than a runtime this build copies".into());
            }
            fs::copy(entry.path(), &dest).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// يشغّل `npm-cli.js` مزيّفًا (يطبع وسائطه) تحت طبقة التوافق، من مجلد عمل معيّن، ويعيد الوسائط التي وصلته.
    /// Node مطلب بناء للمشروع (العارض)، فغيابه فشل صريح لا تخطٍّ صامت (مراجعة Codex 2026-12-04).
    fn npm_arguments_under_the_layer(base: &Path, workspace: &Path, cwd: &Path, args: &[&str], inside_a_run: bool) -> Vec<String> {
        let node = std::process::Command::new("node").arg("--version").output();
        assert!(node.is_ok_and(|o| o.status.success()), "Node.js is required to build POLARIS and to run this test; install it and put node on PATH");
        let compat = base.join(NODE_COMPAT_FILE);
        fs::write(&compat, NODE_COMPAT_JS).unwrap();
        let cli = base.join("node").join("node_modules").join("npm").join("bin");
        fs::create_dir_all(&cli).unwrap();
        fs::write(cli.join("npm-cli.js"), "console.log(JSON.stringify(process.argv.slice(2)));").unwrap();
        let mut command = std::process::Command::new("node");
        command.arg("--require").arg(&compat).arg(cli.join("npm-cli.js")).args(args).current_dir(cwd);
        command.env_remove("POLARIS_EXECUTION").env("POLARIS_WORKSPACE", workspace);
        if inside_a_run {
            command.env("POLARIS_EXECUTION", "1");
        }
        let out = command.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    }

    /// قِيس أصليًّا 2026-12-04 (P08-SBX-NPM-PREFIX-CONFINED: FAIL): `npm prefix` من مجلد بلا مشروع داخل المساحة أعاد
    /// `%TEMP%` المستخدم، لأن npm يتّخذ مشروعًا أقرب مجلد أعلى فيه package.json أو node_modules ولو خارج المساحة. داخل
    /// تشغيل POLARIS يقف البحث عند جذر المساحة؛ خارجها، أو مع `--prefix`/`-g` صريحين، لا يتغيّر شيء.
    #[test]
    fn npm_inside_a_run_takes_its_project_from_the_workspace_never_from_a_folder_above_it() {
        let base = crate::test_scratch::root().join(format!("npm-prefix-{}", crate::ids::new_uuid_v4()));
        let workspace = base.join("ws");
        let noproject = workspace.join("work").join("noproject");
        let project = workspace.join("work").join("proj");
        fs::create_dir_all(&noproject).unwrap();
        fs::create_dir_all(project.join("src")).unwrap();
        fs::write(base.join("package.json"), "{}").unwrap();
        fs::write(project.join("package.json"), "{}").unwrap();
        let same = |a: &str, b: &Path| a.replace('/', "\\").trim_end_matches('\\').eq_ignore_ascii_case(b.to_string_lossy().replace('/', "\\").trim_end_matches('\\'));

        let args = npm_arguments_under_the_layer(&base, &workspace, &noproject, &["prefix"], true);
        assert_eq!(args.len(), 3, "{args:?}");
        assert!(args[0] == "--prefix" && same(&args[1], &noproject) && args[2] == "prefix", "a folder without a project is its own prefix: {args:?}");

        let args = npm_arguments_under_the_layer(&base, &workspace, &project.join("src"), &["run", "build"], true);
        assert!(args[0] == "--prefix" && same(&args[1], &project) && args[2..] == ["run", "build"], "the nearest project inside the workspace is kept: {args:?}");

        for explicit in [&["-g", "ls"][..], &["--prefix=C:\\elsewhere", "ls"][..], &["--prefix", "C:\\elsewhere", "ls"][..]] {
            let args = npm_arguments_under_the_layer(&base, &workspace, &noproject, explicit, true);
            assert_eq!(args, explicit, "an explicit choice is left alone");
        }
        let args = npm_arguments_under_the_layer(&base, &workspace, &noproject, &["prefix"], false);
        assert_eq!(args, ["prefix"], "outside a POLARIS run npm is untouched");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_runtime_is_copied_once_skipping_caches_and_links() {
        let base = crate::test_scratch::root().join(format!("rt-{}", crate::ids::new_uuid_v4()));
        let source = base.join("Python312");
        fs::create_dir_all(source.join("Lib").join("__pycache__")).unwrap();
        fs::write(source.join("python.exe"), b"exe").unwrap();
        fs::write(source.join("python312.dll"), b"dll").unwrap();
        fs::write(source.join("Lib").join("os.py"), b"x").unwrap();
        fs::write(source.join("Lib").join("__pycache__").join("os.cpython-312.pyc"), b"x").unwrap();
        let catalog = RuntimeCatalog { powershell: None, python_source: Some(source.clone()), runtimes_root: Some(base.join("runtimes")), node_source: None };
        assert!(catalog.python().is_none());
        let report = catalog.provision_python().unwrap();
        assert!(!report.reused);
        assert_eq!(report.version, "3.12");
        assert_eq!(report.files, 3);
        let rt = catalog.python().unwrap();
        assert!(rt.home.join("Lib").join("os.py").is_file());
        assert!(!rt.home.join("Lib").join("__pycache__").exists());
        assert!(catalog.provision_python().unwrap().reused);
        let _ = fs::remove_dir_all(base);
    }

    /// DEF-35 (تدقيق 2026-10-29): Python لم يكن يُعدّ إلا بزر في الإعدادات، فلم تُعرض أداته ولم يعرف الوكيل لماذا (M03 وM10
    /// فشلا أصليًّا). Python موجود على الجهاز يكفي لعرض الأداة، ويُعدّ عند أول استعمال.
    #[test]
    fn a_python_found_on_the_computer_is_prepared_on_first_use() {
        let base = crate::test_scratch::root().join(format!("rt-{}", crate::ids::new_uuid_v4()));
        let source = base.join("Python313");
        fs::create_dir_all(source.join("Lib")).unwrap();
        fs::write(source.join("python.exe"), b"exe").unwrap();
        fs::write(source.join("python313.dll"), b"dll").unwrap();
        let catalog = RuntimeCatalog { powershell: None, python_source: Some(source), runtimes_root: Some(base.join("runtimes")), node_source: None };
        assert!(catalog.python().is_none());
        assert!(catalog.python_preparable());
        let (runtime, prepared_now) = catalog.ensure_python().unwrap();
        assert!(prepared_now && runtime.version == "3.13" && catalog.python().is_some());
        assert!(!catalog.ensure_python().unwrap().1, "a ready runtime was prepared again");
        let _ = fs::remove_dir_all(base);
    }

    /// DEF-35 (Node، 2026-11-17): M05 (موقع React مع بناء) فشل لأن الصندوق لا يعرف إلا PowerShell وPython. Node المثبّت على الجهاز
    /// يُنسخ مرة إلى بيانات POLARIS عند أول استعمال كما تُنسخ Python، وتبقى حزم npm كاملة (مجلدات `test` وغيرها جزء منها).
    #[test]
    fn a_node_found_on_the_computer_is_prepared_on_first_use_with_npm_intact() {
        let base = crate::test_scratch::root().join(format!("rt-{}", crate::ids::new_uuid_v4()));
        let source = base.join("nodejs");
        fs::create_dir_all(source.join("node_modules").join("npm").join("test")).unwrap();
        fs::write(source.join("node.exe"), b"exe").unwrap();
        fs::write(source.join("npm.cmd"), b"cmd").unwrap();
        fs::write(source.join("node_modules").join("npm").join("package.json"), br#"{"name":"npm","version":"11.6.0"}"#).unwrap();
        fs::write(source.join("node_modules").join("npm").join("test").join("lib.js"), b"x").unwrap();
        let catalog = RuntimeCatalog { node_source: Some(source), runtimes_root: Some(base.join("runtimes")), ..Default::default() };
        assert!(catalog.node().is_none());
        assert!(catalog.node_preparable());
        let (runtime, prepared_now) = catalog.ensure_node().unwrap();
        assert!(prepared_now && runtime.executable.is_file());
        assert_eq!(runtime.npm_version, "11.6.0");
        assert!(runtime.home.join("node_modules").join("npm").join("test").join("lib.js").is_file(), "npm lost a folder it ships");
        assert_eq!(fs::read_to_string(runtime.home.join(NODE_COMPAT_FILE)).unwrap(), NODE_COMPAT_JS, "the sandbox layer was not installed");
        fs::remove_file(runtime.home.join(NODE_COMPAT_FILE)).unwrap();
        assert!(!catalog.ensure_node().unwrap().1, "a ready runtime was prepared again");
        assert!(runtime.home.join(NODE_COMPAT_FILE).is_file(), "a reused runtime did not get the layer back");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn without_node_on_the_computer_the_reason_says_what_the_user_can_do() {
        let base = crate::test_scratch::root().join(format!("rt-{}", crate::ids::new_uuid_v4()));
        let catalog = RuntimeCatalog { runtimes_root: Some(base.join("runtimes")), ..Default::default() };
        assert!(!catalog.node_preparable());
        let reason = catalog.ensure_node().unwrap_err();
        assert!(reason.contains("install Node.js"), "{reason}");
    }

    #[test]
    fn without_python_on_the_computer_the_reason_says_what_the_user_can_do() {
        let base = crate::test_scratch::root().join(format!("rt-{}", crate::ids::new_uuid_v4()));
        let catalog = RuntimeCatalog { powershell: None, python_source: None, runtimes_root: Some(base.join("runtimes")), node_source: None };
        assert!(!catalog.python_preparable());
        let reason = catalog.ensure_python().unwrap_err();
        assert!(reason.contains("install Python") && reason.contains("Settings"), "{reason}");
    }

    /// R-36: كل نسخة Python يعدّها POLARIS تحمل طبقة توافق الصندوق، والنسخة القائمة تستعيدها إن نقصت.
    #[test]
    fn every_prepared_runtime_carries_the_sandbox_compatibility_layer() {
        let base = crate::test_scratch::root().join(format!("rt-{}", crate::ids::new_uuid_v4()));
        let source = base.join("Python313");
        fs::create_dir_all(source.join("Lib").join("site-packages")).unwrap();
        fs::write(source.join("python.exe"), b"exe").unwrap();
        fs::write(source.join("python313.dll"), b"dll").unwrap();
        let catalog = RuntimeCatalog { powershell: None, python_source: Some(source), runtimes_root: Some(base.join("runtimes")), node_source: None };
        catalog.provision_python().unwrap();
        let site = catalog.python().unwrap().home.join("Lib").join("site-packages");
        let pth = site.join(format!("{SANDBOX_COMPAT_MODULE}.pth"));
        assert_eq!(fs::read_to_string(&pth).unwrap(), format!("import {SANDBOX_COMPAT_MODULE}
"));
        let module = fs::read_to_string(site.join(format!("{SANDBOX_COMPAT_MODULE}.py"))).unwrap();
        assert!(module.contains("POLARIS_EXECUTION") && module.contains("    os.mkdir = _mkdir"), "{module}");
        fs::remove_file(&pth).unwrap();
        assert!(catalog.provision_python().unwrap().reused);
        assert!(pth.is_file(), "a reused runtime did not get the layer back");
        let _ = fs::remove_dir_all(base);
    }
}
