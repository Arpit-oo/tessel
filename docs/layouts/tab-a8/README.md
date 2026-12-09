# Tablet starter layout (6×4)

Six pages for a 10–11" tablet in landscape (portrait is the same grid transposed): **Home**, **Code**, **Studio**, **System**, **Focus**, **Launch**.

To use it, copy the `.toml` files into `%APPDATA%\Tessel\profiles\` (back up yours first) and fix the app paths in `apps.toml`, `home.toml` and `focus.toml` (`<you>` stands for your Windows user name). Tessel reloads them live.

`generate.py` rebuilds the files from one Python list per page: `python generate.py <out-dir> final`.
