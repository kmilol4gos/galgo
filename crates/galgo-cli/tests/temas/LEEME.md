Muestras reales de temas de terminal para los tests de `galgo tema importar`, sin cambios:

- `Monokai Remastered` (Ghostty) y `Ayu Light.itermcolors` (iTerm2) y `Tomorrow Night.toml` (Alacritty): de
  [mbadolato/iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes) (MIT), carpetas `ghostty/`,
  `schemes/` y `alacritty/`.
- `dracula.yaml` (Alacritty, formato YAML antiguo): de
  [alacritty/alacritty-theme](https://github.com/alacritty/alacritty-theme) (Apache-2.0), commit `0ea6ab8`.

Los `*.esperado.toml` son la salida de `galgo tema importar` para cada una; la GUI los carga en sus tests y exige que
cumplan el contraste sin avisos.
