# 兼容清单

`compat/qq.json` 决定某个 QQ 构建能不能加载 payload。bridge 在注入前读它，
命中坏版本就拒绝注入；`require_manifest_pass` 打开时，清单没通过还会直接
拒绝启动。清单在启动时从仓库的 raw 地址拉取，取不到再读随包分发的副本，
所以**合并进 main 就生效**，不用等发版。

## 1. 字段

| 字段 | 说明 |
| --- | --- |
| `platform` | `linux` 或 `windows`。缺省表示对任何平台生效，用于手写的粗粒度条目 |
| `build` | 构建号，取自 `package.json` 的 `buildVersion` / `build` / `buildNumber` |
| `version` | 版本号，取自 `package.json` 的 `version`，例如 `3.2.36` |
| `reason` | 只出现在 `knownBadVersions`，会原样写进 `status.error` |
| `note` | 只出现在 `knownGoodVersions`，记录依据 |

两条匹配规则：

- **`build` 是唯一键。** 带 `build` 的条目只对那个构建生效，`version` 只是挂在
  它上面的属性——同一个版本号可能对应多个构建。
- **不带 `build` 的条目按 `version` 覆盖该版本的全部构建**，用于「这一版全线坏」
  这种粗粒度判断。

`minVersion` 是全局值，不区分平台。Linux 与 Windows 的版本线不同，需要按平台
分别设下限时，改用 `knownBadVersions` 逐条列出。

## 2. 提交报告

打开 issue 选「QQ 版本兼容性报告」，填平台、结论、版本与依据，然后勾选正文最后
的确认框。勾选会触发 `compat intake` 工作流：

1. 解析正文，校验平台、结论、版本格式与依据
2. 按 `(platform, build)` 查重，已在清单里就回一条说明，不开 PR
3. 与相反结论冲突时不自动写入，打 `compat:conflict` 交人判断
4. 通过则插入条目、按 schema 校验、开 PR，正文带 `Closes #<issue>`

版本支持两种写法：

- 完整：`3.2.36-54395`（SemVer-BuildVer）
- 仅构建号：`54395`

仅构建号的报告先入库，之后有人补上版本号时，工作流会把 `version` 补进同一条目，
而不是新增一行。

PR 的提交者写成发起者的 noreply 邮箱与 user_id，提交信息带 `[skip ci]`——
清单变更不涉及代码，`ci.yml` 也用 `paths-ignore` 跳过了 `compat/**`。

## 3. 合并与 rebase

数组按 `(platform, build)` 排序，一元素一行，新增条目只插入不重排，所以多个 PR
通常落在不同行上，不会互相冲突。

main 每次前进都会触发 `compat rebase` 工作流，把挂着的 intake PR 逐个 rebase：

- 干净 → `--force-with-lease` 推回
- 冲突 → 打 `compat:needs-rebase`，等人处理
- 干净但 rebase 后出现重复的 `(platform, build)` → 说明已被别的 PR 覆盖，直接关掉

合并需要人工 review。分支保护建议要求 1 个 approving review 并勾选
「Require branches to be up to date」，这样 auto-merge 只在人工批准后才生效。

## 4. 标签

| 标签 | 来源 |
| --- | --- |
| `compat` | issue 模板自带，intake PR 也带 |
| `compat:invalid` | 格式校验未通过 |
| `compat:conflict` | 与已有条目结论相反 |
| `compat:needs-rebase` | rebase 冲突，需要人工处理 |
