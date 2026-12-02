# 星原探索地图

《蓝色星原：旅谣》的非官方 Windows 辅助。用地图定位角色、查找奇遇和奇波，也可以在本机读取等级、主线任务和星临图志进度。程序无需 AI 服务。

## 构建

适用更新过的 64 位 Windows 10 或 Windows 11。克隆本仓库后，准备有权使用的本地资源。

- 在项目根目录放入可使用的图标，命名为 AppIcon.ico。
- 将公测版本 3217420 所需的底图、点位、图鉴数据和贴图放入 地图数据\3217420。目录结构见下方。

~~~text
地图数据/
  3217420/
    <按应用缓存键命名的底图、点位等 .bin 文件>
    chipo-catalog.json
    chipo-area-roster.json
    chipo-portraits.png
    chipo-portraits.txt
    teleport-simple-blue.png
    teleport-star-blue.png
~~~

在项目根目录打开 Windows PowerShell。以下命令使用系统的 .NET Framework 编译器生成 StarbondMap.exe 并运行自测。

~~~powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\build.ps1 -SelfTest
~~~

## 使用

- 双击本机构建出的 StarbondMap.exe。需要简体中文识别组件时，程序会提示安装并发起 Windows 安装流程。
- 游戏使用 16:9 窗口模式。点「定位」「寻找奇遇」或「寻找奇波」时开始读取小地图。
- 「寻找奇遇」可以指引最近的未完成点位，也可以筛选空中奇遇。自动识别漏掉时，点地图上的奇遇，再点「标记已完成」。
- 「寻找奇波」按地区筛选。点图鉴卡片可以查看刷新点，定位后地图会显示辅助线和进度。
- 「自动读取」更新星识、家园等级和当前主线。「重新扫描图鉴」独立刷新星结进度。这两项操作需要游戏处于前台，可以随时点「结束操作」中止。
- 本机进度保存在 %LocalAppData%\星原探索地图。

## 许可

本仓库的原创源码、构建脚本和文档采用 [PolyForm Noncommercial License 1.0.0](LICENSE)。在许可允许的用途内，可以使用、修改和再分发，分发时须附上许可证或其链接，以及 [NOTICE](NOTICE) 中的 Required Notice。商业用途须另行取得授权。非营利组织等机构的适用范围以许可证正文为准。

构建所需的游戏画面、地图、图鉴和其他第三方资源的权利归各自权利人。该许可适用于仓库内的原创内容。感谢 [星原档案室](https://promilia.wiki/) 和 [Nod Wiki](https://nod.wiki/zh-cn/azur-promilia/) 的社区资料整理。
