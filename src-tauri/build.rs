fn main() {
    // `tauri_build` mete `icons/icon.ico` en el `.exe` (y `generate_context!`
    // lo usa para la ventana y la bandeja), pero solo se vuelve a correr si
    // cambian `tauri.conf.json` o `capabilities/`. Así, cambiar el ícono
    // también recompila.
    println!("cargo:rerun-if-changed=icons");
    tauri_build::build()
}
