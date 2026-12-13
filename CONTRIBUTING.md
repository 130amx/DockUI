# Contribuir

¡Gracias por querer ayudar!

## Antes de empezar

- Para un cambio grande, abre primero una issue y lo hablamos.
- Para un error, cuenta qué hiciste, qué esperabas y qué pasó. Indica tu versión de Windows y de Docker Desktop.

## Preparar el entorno

Sigue la sección **Desarrollo** del [README](README.md).

## Antes de abrir un pull request

```powershell
npm run typecheck
cargo clippy --workspace --all-targets   # sin avisos
cargo test --workspace
```

- Los textos de la interfaz van en español.
- Toda acción destructiva debe pedir confirmación y decir qué recurso se va a tocar.
- NodeX nunca borra ni reescribe notas del usuario sin que lo pida.
- Si cambias un modelo de Rust que se exporta a TypeScript, ejecuta `npm run gen:types`.
