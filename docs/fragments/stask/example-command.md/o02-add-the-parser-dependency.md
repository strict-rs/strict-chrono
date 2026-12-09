## Add the parser dependency

The root `[workspace.dependencies]` declares `thiserror` and `template-stask`. Declare `bpaf` and `template-core` there as well, then add all four to the `stask` dependencies. `bpaf` builds the parser, `template-core` renders the handler's output, and `thiserror` derives the typed registration errors.

```toml
[dependencies]
bpaf.workspace = true
thiserror.workspace = true
template-core.workspace = true
template-stask.workspace = true
```
