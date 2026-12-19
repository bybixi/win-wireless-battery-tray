// Optional devices and monitoring must not load their service DLLs into the idle tray.
// Modules live for the lifetime of the process; all entry points are from System32.
macro_rules! delayed {
 ($dll:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$fail:expr) => {
 #[allow(non_snake_case)]
 unsafe fn $name($($arg:$ty),*)->$ret{
 type Call=unsafe extern "system" fn($($ty),*)->$ret;
 static FUNC:std::sync::OnceLock<Option<Call>>=std::sync::OnceLock::new();
 let f=FUNC.get_or_init(||{
 use windows_sys::Win32::System::LibraryLoader::*;
 let h=LoadLibraryExW(crate::platform::wide($dll).as_ptr(),std::ptr::null_mut(),LOAD_LIBRARY_SEARCH_SYSTEM32);
 if h.is_null(){return None}
 let addr=GetProcAddress(h,concat!(stringify!($name),"\0").as_ptr())?;
 Some(std::mem::transmute::<unsafe extern "system" fn()->isize,Call>(addr))
 });
 match f{Some(call)=>call($($arg),*),None=>$fail}
 }
 }
}
