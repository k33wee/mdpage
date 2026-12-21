<!-- A page for the picture of the README of mdpage: a small project, made up
     for it. mdpage reads it as it is. -->

<!--center-->
<img src="docs/logo.svg" width="88" alt="starlog logo">

# starlog

<!--badge build|passing|#3fb950--> <!--badge version|1.4.2|#73e2a7--> <!--badge license|MIT|#dfb317-->
English · [Italiano](README.it.md)
<!--/center-->

A log viewer for the terminal: **one binary**, no config file, and your logs are a page you scroll, search and filter.

<img src="docs/terminal.png" alt="starlog: three services side by side" width="760">

*Screenshots use sample data.*

## Install

```sh
cargo install starlog
starlog open app.log
```

## Keys

| Key       | Does                          |
| --------- | ----------------------------- |
| `j`, `k`  | next line, previous line      |
| `/`       | search                        |
| `f`       | filter by level               |
| `Space`   | play: follow the end of file  |

## Why

1. **No server.** It reads the file; nothing else runs.
2. **One window.** Three services side by side:
   - `web`, the requests,
   - `worker`, the queue.
3. **Fast.** A million lines open in under a second.

- [x] Follow the file
- [ ] Highlight JSON

> Logs are a story told backwards.

---

<details>
<summary>More screenshots</summary>

<img src="docs/terminal.png" alt="the main window" width="620"> <img src="docs/detail.png" alt="one line in detail" width="300">

</details>
