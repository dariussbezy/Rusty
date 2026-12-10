//! Starts activities: another app (Rusty Manager) or Discord again after a
//! restart, and finds the app's real `files` directory.

use std::{
   ffi::CString,
   path::PathBuf,
   ptr,
};

use jni_sys::{
   JNIEnv,
   jobject,
   jvalue,
};

use crate::{
   jvm::{
      self,
      Class,
      STRING,
      class,
      jni,
      method,
      signature,
   },
};

const ACTIVITY_THREAD: Class = class!(android::app::ActivityThread);
const APPLICATION: Class = class!(android::app::Application);
const INTENT: Class = class!(android::content::Intent);
const FILE: Class = class!(java::io::File);

const FLAG_ACTIVITY_NEW_TASK: i32 = 0x1000_0000;
const PACKAGE_MANAGER: Class = class!(android::content::pm::PackageManager);
const COMPONENT_NAME: Class = class!(android::content::ComponentName);

/// The app's real `files` directory from `Application.getFilesDir()`, which
/// matches Android's `FileProvider` `<files-path>` root on both internal
/// storage and adopted SD cards (`/mnt/expand/<uuid>/user/<uid>/<pkg>/files`).
pub fn files_dir() -> Option<PathBuf> {
   let env = jvm::env()?;
   // SAFETY: `env` is this thread's, and every local ref is popped below.
   unsafe {
      if jni!(env, PushLocalFrame, 16) != 0 {
         return None;
      }
      let result = application(env).and_then(|app| {
         let app_class = jni!(env, GetObjectClass, app);
         let get_files = method(env, app_class, c"getFilesDir", signature!(() -> FILE))?;
         let dir = checked(
            env,
            jni!(env, CallObjectMethodA, app, get_files, ptr::null()),
            "no files dir",
         )?;
         let file_class = FILE.find(env)?;
         let get_path = method(
            env,
            file_class,
            c"getAbsolutePath",
            signature!(() -> STRING),
         )?;
         let path = checked(
            env,
            jni!(env, CallObjectMethodA, dir, get_path, ptr::null()),
            "no files dir path",
         )?;
         jvm::read_string(env, path)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| "empty files dir path".to_owned())
      });
      jni!(env, PopLocalFrame, ptr::null_mut());
      result
         .inspect_err(|err| log::warn!("install: getFilesDir failed: {err}"))
         .ok()
   }
}

/// Opens another installed app, like Rusty Manager, on its launcher activity.
/// Fails when the app is not installed or has no launcher activity.
pub fn launch(package: &str) -> Result<(), String> {
   let package = CString::new(package).map_err(|err| err.to_string())?;
   let env = jvm::env().ok_or("no JNI env")?;
   // SAFETY: `env` is this thread's, and every reference made here is local
   // to the frame popped below. Each call's exception is checked before its
   // result is used.
   unsafe {
      if jni!(env, PushLocalFrame, 16) != 0 {
         return Err(failure(env, "out of local references"));
      }
      let result = application(env).and_then(|app| {
         let app_class = jni!(env, GetObjectClass, app);
         let get_manager = method(
            env,
            app_class,
            c"getPackageManager",
            signature!(() -> PACKAGE_MANAGER),
         )?;
         let manager = checked(
            env,
            jni!(env, CallObjectMethodA, app, get_manager, ptr::null()),
            "no package manager",
         )?;
         let launch_intent = method(
            env,
            PACKAGE_MANAGER.find(env)?,
            c"getLaunchIntentForPackage",
            signature!((STRING) -> INTENT),
         )?;
         let name = jni!(env, NewStringUTF, package.as_ptr());
         let intent = checked(
            env,
            jni!(
               env,
               CallObjectMethodA,
               manager,
               launch_intent,
               [jvalue { l: name }].as_ptr()
            ),
            "the app is not installed",
         )?;
         let intent_class = INTENT.find(env)?;
         let add_flags = method(env, intent_class, c"addFlags", signature!((int) -> INTENT))?;
         jni!(
            env,
            CallObjectMethodA,
            intent,
            add_flags,
            [jvalue {
               i: FLAG_ACTIVITY_NEW_TASK,
            }]
            .as_ptr()
         );
         if jni!(env, ExceptionCheck) {
            return Err(failure(env, "could not make the Intent"));
         }
         let start = method(
            env,
            app_class,
            c"startActivity",
            signature!((INTENT) -> void),
         )?;
         jni!(
            env,
            CallVoidMethodA,
            app,
            start,
            [jvalue { l: intent }].as_ptr()
         );
         if jni!(env, ExceptionCheck) {
            return Err(failure(env, "the app did not open"));
         }
         Ok(())
      });
      jni!(env, PopLocalFrame, ptr::null_mut());
      result
   }
}

/// Starts Discord's launcher activity in a fresh task and ends this process,
/// so Discord comes back as if relaunched. Returns only when that fails.
pub fn restart() -> Result<(), String> {
   let env = jvm::env().ok_or("no JNI env")?;
   // SAFETY: `env` is this thread's, and every reference made here is local
   // to the frame popped below. Each call's exception is checked before its
   // result is used.
   unsafe {
      if jni!(env, PushLocalFrame, 16) != 0 {
         return Err(failure(env, "out of local references"));
      }
      let result = application(env).and_then(|app| {
         let app_class = jni!(env, GetObjectClass, app);
         let package_name = method(env, app_class, c"getPackageName", signature!(() -> STRING))?;
         let package = checked(
            env,
            jni!(env, CallObjectMethodA, app, package_name, ptr::null()),
            "no package name",
         )?;
         let get_manager = method(
            env,
            app_class,
            c"getPackageManager",
            signature!(() -> PACKAGE_MANAGER),
         )?;
         let manager = checked(
            env,
            jni!(env, CallObjectMethodA, app, get_manager, ptr::null()),
            "no package manager",
         )?;
         let launch_intent = method(
            env,
            PACKAGE_MANAGER.find(env)?,
            c"getLaunchIntentForPackage",
            signature!((STRING) -> INTENT),
         )?;
         let launch = checked(
            env,
            jni!(
               env,
               CallObjectMethodA,
               manager,
               launch_intent,
               [jvalue { l: package }].as_ptr()
            ),
            "Discord has no launcher activity",
         )?;
         let intent_class = INTENT.find(env)?;
         let get_component = method(
            env,
            intent_class,
            c"getComponent",
            signature!(() -> COMPONENT_NAME),
         )?;
         let component = checked(
            env,
            jni!(env, CallObjectMethodA, launch, get_component, ptr::null()),
            "the launcher activity has no component",
         )?;
         // A new task that clears the old one, as Android's own relaunch does.
         let make_restart = jvm::static_method(
            env,
            intent_class,
            c"makeRestartActivityTask",
            signature!((COMPONENT_NAME) -> INTENT),
         )?;
         let intent = checked(
            env,
            jni!(
               env,
               CallStaticObjectMethodA,
               intent_class,
               make_restart,
               [jvalue { l: component }].as_ptr()
            ),
            "could not make the restart Intent",
         )?;
         let start = method(
            env,
            app_class,
            c"startActivity",
            signature!((INTENT) -> void),
         )?;
         jni!(
            env,
            CallVoidMethodA,
            app,
            start,
            [jvalue { l: intent }].as_ptr()
         );
         if jni!(env, ExceptionCheck) {
            return Err(failure(env, "Discord did not restart"));
         }
         Ok(())
      });
      jni!(env, PopLocalFrame, ptr::null_mut());
      result?;
   }
   // The activity manager already holds the start request and launches a new
   // process once this one is gone. SIGKILL skips Discord's own teardown, which
   // could hang or report a crash.
   // SAFETY: signals this process only.
   unsafe { libc::kill(libc::getpid(), libc::SIGKILL) };
   Ok(())
}

/// The app's `Application`.
///
/// # Safety
///
/// `env` is the current thread's `JNIEnv`, inside a local frame.
pub unsafe fn application(env: *mut JNIEnv) -> Result<jobject, String> {
   // SAFETY: forwarded from `open`.
   unsafe {
      let thread = ACTIVITY_THREAD.find(env)?;
      let current = jvm::static_method(
         env,
         thread,
         c"currentApplication",
         signature!(() -> APPLICATION),
      )?;
      checked(
         env,
         jni!(env, CallStaticObjectMethodA, thread, current, ptr::null()),
         "no Application",
      )
   }
}

/// `object` unless the call that made it threw or returned null.
///
/// # Safety
///
/// `env` is the current thread's `JNIEnv`.
unsafe fn checked(env: *mut JNIEnv, object: jobject, what: &str) -> Result<jobject, String> {
   // SAFETY: forwarded from the caller.
   unsafe {
      if jni!(env, ExceptionCheck) || object.is_null() {
         return Err(failure(env, what));
      }
   }
   Ok(object)
}

/// The pending exception's text, or `what` when there is none.
unsafe fn failure(env: *mut JNIEnv, what: &str) -> String {
   // SAFETY: forwarded from the caller.
   unsafe { jvm::take_exception(env) }
      .map_or_else(|| what.to_owned(), |thrown| format!("{what}: {thrown}"))
}
