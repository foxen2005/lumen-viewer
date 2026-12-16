//! Puts the application's icon into the executable itself, so the Explorer, the task bar
//! and the Alt+Tab list show it on the file rather than a blank sheet. The icon the
//! window carries at run time is set separately, in `main`.
fn main() {
    println!("cargo:rerun-if-changed=assets/icons/app.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icons/app.ico");
        resource.set("FileDescription", "Lumen Viewer");
        resource.set("ProductName", "Lumen Viewer");
        // Not fatal: without the Windows SDK's resource compiler the icon simply is not
        // embedded, and a build on another machine should not fall over for that.
        if let Err(why) = resource.compile() {
            println!("cargo:warning=no se pudo incrustar el icono: {why}");
        }
    }
}
