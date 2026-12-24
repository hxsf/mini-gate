# mini-gate

使用 Rust Edition 2024 和 Pingora 0.9.1 实现的 HTTP 反向代理。支持按 Host 和路径前缀匹配、上游组轮询，以及可选的只读管理界面。

```mermaid
flowchart LR
    C["HTTP 客户端"] --> G["ProxyHttp · 127.0.0.1:8080"]
    G --> A["后端 A · 8001"]
    G --> B["后端 B · 8002"]
    Browser["浏览器"] --> Admin["ServeHttp · 127.0.0.1:9090"]
    Config["当前配置"] --> G
    Config --> Admin
```

## 本地运行

将示例保存为 `config.json`。在本机 8001 和 8002 端口启动 HTTP 后端即可验证代理。只查看管理界面时，可以先不启动后端。

```json
{
  "upstreams": {
    "pool": { "servers": ["127.0.0.1:8001", "127.0.0.1:8002"] },
    "web": { "servers": ["127.0.0.1:8001"] }
  },
  "routes": [
    { "host": "example.local", "path_prefix": "/api", "upstream": "pool" },
    { "host": "", "path_prefix": "/", "upstream": "web" }
  ]
}
```

从仓库根目录运行。省略 `--admin` 时仅启动代理。`-d` 或 `--root-dir` 指定相对配置路径的基准目录，默认为当前目录。

```sh
cargo run --locked -- -c config.json --admin 127.0.0.1:9090
```

在另一个终端请求代理。第一条命中的规则生效，空 Host 匹配任意主机。路径区分大小写，按路径段匹配，忽略查询串。

```sh
curl -i -H 'Host: example.local' http://127.0.0.1:8080/api/users
curl -i http://127.0.0.1:8080/
```

## 管理界面

打开 [mini-gate](http://127.0.0.1:9090/)，按 `/` 搜索路由，选中一行查看转发路径。点击上游组可反查关联路由。运行状态页展示运行时间、配置版本和 ETag。侧栏可切换中英文和深浅主题。

页面通过同源的 `GET /api/healthz`、`GET /api/status` 和 `GET /api/config` 读取信息。在线标记仅表示管理服务可用。当前修改配置文件后需重启进程。

[管理服务](src/admin.rs) 用 `include_bytes!` 嵌入 [web/](web/) 下的原生 HTML、CSS、JavaScript 和图标。修改前端后重新运行 Cargo 即可，无需安装前端构建工具或单独部署资源目录。

### 用手机访问

`--admin` 指定管理服务的监听地址。只在本机使用时可绑定 `127.0.0.1`。如需从手机访问，将下例中的 `192.168.1.20` 换成网关所在电脑的局域网 IP。

```sh
cargo run --locked -- -c config.json --admin 192.168.1.20:9090
```

手机连接同一局域网后，在浏览器打开 `http://192.168.1.20:9090/`，地址也要相应替换。代理仍监听 `127.0.0.1:8080`。管理服务当前使用明文 HTTP，未启用鉴权。能连到该端口的设备都可以读取完整配置，请仅在可信网络使用，并通过防火墙限制访问范围。

## 开发

学习版本为 Pingora 0.9.1。查阅 [Pingora 文档](https://docs.rs/pingora/0.9.1/pingora/) 和 [ProxyHttp 接口](https://docs.rs/pingora-proxy/0.9.1/pingora_proxy/trait.ProxyHttp.html) 时，请与 `Cargo.lock` 中的版本核对。

本机课程索引位于 `teacher/README.md`。课程文档、演示和测试后端仅用于本地练习，未纳入版本控制。构建网关无需该目录。
