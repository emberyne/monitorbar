'use strict';
/* Tiny i18n layer for the static UI + dynamic strings.
 *
 * Source strings double as keys, which keeps the HTML free of translation
 * attributes. Static text/attributes are translated by walking the DOM;
 * dynamic strings call t('...') explicitly.
 */
(function () {
  const EN = {
    // ---------- main window: static ----------
    '1 分钟': '1 min',
    '1 小时': '1 hour',
    '1 秒': '1 s',
    '10 分钟': '10 min',
    '2 秒': '2 s',
    '24 小时': '24 h',
    '3 秒': '3 s',
    'ACPI 热区为近似值。运行 LibreHardwareMonitor 并开启 Web 服务器（端口 8085）后，会自动切换为 CPU 封装精确温度，无需其它配置。':
      'ACPI thermal zones are approximate. Run LibreHardwareMonitor with its web server enabled (port 8085) to switch to the exact CPU package temperature automatically.',
    'CPU 温度': 'CPU temp',
    'CPU 温度来源': 'CPU temperature source',
    'GPU 温度': 'GPU temp',
    'GPU温': 'GPU temp',
    '· 已运行': '· Up',
    '主屏': 'Primary',
    '任务栏停靠': 'Taskbar dock',
    '任务栏停靠模式下可直接左右拖动胶囊；拖动后点上方按钮恢复贴靠。':
      'In taskbar dock mode you can drag the pill left/right; the alignment buttons above snap it back.',
    '任务栏屏幕': 'Taskbar monitor',
    '侧边抽屉': 'Side drawer',
    '全屏时自动隐藏': 'Hide in fullscreen',
    '全屏时静音告警': 'Mute alerts in fullscreen',
    '内存': 'Memory',
    '写': 'Write',
    '刷新间隔': 'Refresh interval',
    '前往下载': 'Download',
    '副屏': 'Secondary',
    '午夜': 'Midnight',
    '右侧': 'Right',
    '外观': 'Appearance',
    '居中': 'Center',
    '展开 / 收起面板': 'Toggle panel',
    '峰值取窗口内最高值': 'Peak is the highest value in the window',
    '左侧': 'Left',
    '底部贴条': 'Bottom strip',
    '开机自启': 'Start with Windows',
    '快捷键': 'Hotkeys',
    '打开进程管理': 'Open process manager',
    '抽屉方向 / 屏幕': 'Drawer side / monitor',
    '持续超过阈值时提醒，同一项 10 分钟内不重复；回落到阈值以下后重新布防。静音只关闭弹窗，历史照常记录。':
      'Alerts repeat at most every 10 minutes while above the threshold and re-arm after falling below. Mute only hides the popup; history is still recorded.',
    '时间': 'Time',
    '显示模块': 'Modules',
    '显示模式': 'Display mode',
    '暖阳': 'Sunset',
    '暮紫': 'Violet',
    '最近告警': 'Recent alerts',
    '未静音': 'Not muted',
    '极光': 'Aurora',
    '检查更新': 'Check for updates',
    '检查中…': 'Checking…',
    '下载并安装': 'Download & install',
    '自动检查更新（每 24 小时最多一次）': 'Check for updates automatically (at most once every 24 h)',
    '启动时自动检查更新（每 24 小时最多一次）。': 'Checks for updates on startup (at most once every 24 hours).',
    '发现新版本': 'Update available',
    '查看': 'View',
    '浅色': 'Light',
    '深色': 'Dark',
    '清空': 'Clear',
    '温度': 'Temperature',
    '点击穿透': 'Click-through',
    '版本与更新': 'Version & updates',
    '电池': 'Battery',
    '磁盘': 'Disk',
    '磁盘 I/O': 'Disk I/O',
    '磁盘 IO': 'Disk I/O',
    '磁盘余量低于': 'Alert when disk free below',
    '窗口不透明度': 'Window opacity',
    '经典': 'Classic',
    '网络': 'Network',
    '网络统计接口': 'Network interface',
    '胶囊显示项': 'Pill items',
    '自动（排除虚拟网卡）': 'Auto (exclude virtual adapters)',
    '自定义强调色': 'Custom accent',
    '获取精确温度': 'Get exact temperature',
    '虚拟内存': 'Virtual memory',
    '覆盖 CPU / 内存 / GPU 与图表颜色': 'Overrides CPU / memory / GPU and chart colors',
    '设置': 'Settings',
    '读': 'Read',
    '贴靠位置': 'Alignment',
    '跟随系统': 'System',
    '进程占用 TOP6': 'Top 6 processes',
    '适配透明任务栏': 'Transparent taskbar mode',
    '配合 TranslucentTB 等透明任务栏：胶囊四角全圆角，底部不再贴平。':
      'For TranslucentTB and similar: the pill gets fully rounded corners and no longer sits flush.',
    '配色': 'Accent',
    '重置位置（恢复底部贴靠）': 'Reset position (restore bottom dock)',
    '阈值告警': 'Threshold alerts',
    '静音 1 小时': 'Mute for 1 hour',
    '靠右': 'Right',
    '靠左': 'Left',
    '（托盘可解锁）': '(unlock from tray)',
    '（超出时弹出提醒）': '(popup when exceeded)',
    '语言 / Language': 'Language',
    '语言': 'Language',
    '中文': '中文',
    'English': 'English',
    '关闭': 'Close',

    // ---------- main window: attributes ----------
    '收起': 'Collapse',
    '趋势': 'Trends',
    '返回': 'Back',
    '进程管理': 'Process manager',
    '选择强调色': 'Pick accent color',

    // ---------- dynamic: status / units ----------
    '本次隐藏': 'Hide this time',
    ' 余量': ' free',
    ' 分': ' min',
    ' 分钟': ' min',
    ' 天 ': 'd ',
    ' 小时 ': 'h ',
    ' 条': ' entries',
    '1 分钟前': '1 min ago',
    '10 分钟前': '10 min ago',
    '1 小时前': '1 h ago',
    '24 小时前': '24 h ago',
    '1 分钟粒度 · 刚开始记录': '1-minute samples · just started',
    '1 分钟粒度 · 满 24 小时': '1-minute samples · full 24 h',
    '1 分钟粒度 · 已记录 {h} 小时': '1-minute samples · {h} h recorded',
    'CPU 占用过高': 'CPU usage high',
    'CPU 温度过高': 'CPU temperature high',
    'GPU 温度过高': 'GPU temperature high',
    '内存占用过高': 'Memory usage high',
    '磁盘空间不足': 'Low disk space',
    '磁盘 {m} 余量': 'Disk {m} free',
    '磁盘余量': 'Disk free',
    '不可用（无热区传感器）': 'Unavailable (no thermal zone sensor)',
    'ACPI 热区': 'ACPI thermal zone',
    '低于': 'below',
    '低于下限 {v}{u}': 'Below minimum {v}{u}',
    '余 {v}': 'Free {v}',
    '余 ': 'Free ',
    '余量': 'Free',
    '使用电池': 'On battery',
    '充电中': 'Charging',
    '共 {n} 条': 'Total {n}',
    '剩余 {v}': 'Free {v}',
    '剩余 ': 'Free ',
    '发现新版本 v{v}': 'New version v{v}',
    '取消静音': 'Unmute',
    '剩余 {n} 分钟': 'Mute: {n} min left',
    '含系统缓存，与任务管理器“使用中”口径一致':
      'Includes system cache, same as Task Manager\'s "In use".',
    '含系统缓存，与任务管理器“使用中”口径一致。':
      'Includes system cache, same as Task Manager\'s "In use".',
    '峰值 {v} · {t}': 'Peak {v} · {t}',
    '峰值取窗口内最高值': 'Peak in the selected window',
    '已是最新版本（v{v}）': 'Up to date (v{v})',
    '当前': 'Current',
    '检查失败：{e}': 'Check failed: {e}',
    '正在检查…': 'Checking…',
    '正在下载更新…': 'Downloading update…',
    '正在下载更新 {p}%…': 'Downloading update {p}%…',
    '下载中…': 'Downloading…',
    '下载中 {p}%': 'Downloading {p}%',
    '正在安装…': 'Installing…',
    '正在安装更新，MonitorBar 会自动重启…': 'Installing update. MonitorBar will restart automatically…',
    '更新失败：{e}': 'Update failed: {e}',
    '发现新版本 v{v}（绿色版请手动下载替换）': 'New version v{v} available (portable: download manually)',
    '自动检查已关闭，可手动检查更新。': 'Automatic checks are off. You can check manually.',
    '安装版': 'Installer',
    '绿色版': 'Portable',
    '未知错误': 'Unknown error',
    '此电脑': 'This PC',
    '现在': 'Now',
    '磁盘 {v}': 'Disk {v}',
    '累计 ↓': 'Total ↓',
    '超过阈值 {v}{u}': 'Above threshold {v}{u}',
    '阈 {v}{u}': 'Threshold {v}{u}',
    '阈值': 'Threshold',
    '静音 1 小时': 'Mute for 1 hour',
    '另有 {n} 个分区 · 共 {total} · 可用 {free}': '{n} more partitions · {total} total · {free} free',

    // ---------- process manager ----------
    '优先级': 'Priority',
    '低于正常': 'Below normal',
    '发布者': 'Publisher',
    '名称': 'Name',
    '启动时间': 'Started',
    '复制路径': 'Copy path',
    '实时': 'Realtime',
    '正常': 'Normal',
    '磁盘读写': 'Disk I/O',
    '空闲': 'Idle',
    '结束进程': 'End process',
    '结束进程树': 'End process tree',
    '运行时长': 'Uptime',
    '进程': 'Process',
    '进程管理 - MonitorBar': 'Process Manager - MonitorBar',
    '高': 'High',
    '高于正常': 'Above normal',
    '搜索进程名或 PID…': 'Search name or PID…',
    '关闭 (Esc)': 'Close (Esc)',
    '关闭详情': 'Close details',
    '刷新': 'Refresh',
    '单核百分比，多线程进程可超过 100%': 'Per-core percentage; multithreaded processes can exceed 100%',
    '暂停刷新（便于观察）': 'Pause refresh',
    '进程磁盘读写速率（累计值差分）': 'Per-process disk I/O rate',
    ' · 写 ': ' · W ',
    ' · 已暂停': ' · paused',
    ' 个进程': ' processes',
    '{n} 个进程': '{n} processes',
    '复制失败': 'Copy failed',
    '已复制路径': 'Path copied',
    '已复制：{v}': 'Copied: {v}',
    '已结束进程 {pid}': 'Process ended: {pid}',
    '已设置优先级': 'Priority updated',
    '正在读取进程…': 'Loading processes…',
    '没有匹配的进程': 'No matching processes',
    '确认': 'Confirm',
    '确认结束': 'Confirm end',
    '读取中…': 'Loading…',
    '路径不可用（可能需要管理员权限）': 'Path unavailable (administrator rights may be required)',
    ' · 显示前 {n}': ' · first {n} shown',
    '已结束 {n} 个进程': 'Ended {n} processes',
    '确认结束 {n} 个': 'Confirm end {n}',
    '结束进程树 ({n})': 'End tree ({n})',
    '结束进程失败': 'Failed to end the process',
    '读 {r} · 写 {w}': 'Read {r} · Write {w}',
    '读 {r} · 写 {w} · {s}': 'Read {r} · Write {w} · {s}',

    // ---------- alert window ----------
    'MonitorBar 提醒': 'MonitorBar Alert',
    '提醒': 'Alert',

    // ---------- backend errors ----------
    '不能结束 MonitorBar 自身': 'Cannot end MonitorBar itself',
    '进程不存在或已退出': 'Process not found or already exited',
    '拒绝访问：该进程需要管理员权限才能结束': 'Access denied: administrator rights are required',
    '结束进程失败（可能权限不足）': 'Failed to end the process (insufficient permissions?)',
    '未能结束任何进程（可能需要管理员权限）': 'No process could be ended (administrator rights may be required)',
    '无法打开进程（可能需要管理员权限）': 'Cannot open the process (administrator rights may be required)',
    '设置优先级失败（可能权限不足）': 'Failed to set priority (insufficient permissions?)',
    '未知的优先级': 'Unknown priority',
    '无法连接更新服务器': 'Cannot connect to the update server',
    '更新检查超时': 'The update check timed out',
    '未配置更新地址': 'No update endpoint is configured',
    '更新地址必须使用 HTTPS': 'The update endpoint must use HTTPS',
    '更新服务器返回的内容无效': 'The update server returned an invalid response',
    '当前平台没有可用的更新包': 'No update package is available for this platform',
    '更新包签名校验失败': 'Update signature verification failed',
    '正在检查更新，请稍候': 'An update check is already running',
    '正在安装更新': 'An update is already being installed',
    '绿色版请手动下载新版本': 'Portable builds must download the new version manually',
    '当前已是最新版本': 'You are already on the latest version',
  };

  let lang = 'zh';
  const textOrig = new WeakMap();
  const attrOrig = new WeakMap();

  function resolve(pref) {
    if (pref === 'zh' || pref === 'en') return pref;
    const n = (navigator.language || 'en').toLowerCase();
    return n.startsWith('zh') ? 'zh' : 'en';
  }

  function norm(s) {
    return String(s == null ? '' : s).replace(/\s+/g, ' ').trim();
  }

  function t(key, vars) {
    let s = (lang === 'en' && EN[key] != null) ? EN[key] : key;
    if (vars) {
      s = s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] != null ? String(vars[k]) : m));
    }
    return s;
  }

  function trText(node) {
    // restore first: after an en→zh switch the node holds the English text,
    // which no longer matches a Chinese dictionary key
    if (lang === 'zh' && textOrig.has(node)) {
      node.nodeValue = textOrig.get(node);
      return;
    }
    const raw = node.nodeValue;
    const key = norm(raw);
    if (!key || EN[key] == null) return;
    if (!textOrig.has(node)) textOrig.set(node, raw);
    if (lang === 'en') {
      const trimmed = raw.trim();
      node.nodeValue = raw.replace(trimmed, EN[key]);
    }
  }

  function trAttrs(el) {
    const old = attrOrig.get(el);
    if (lang === 'zh' && old) {
      for (const a of Object.keys(old)) el.setAttribute(a, old[a]);
      return;
    }
    for (const a of ['title', 'placeholder', 'aria-label']) {
      const val = el.getAttribute(a);
      if (!val) continue;
      const key = norm(val);
      if (EN[key] == null) continue;
      let store = attrOrig.get(el);
      if (!store) { store = {}; attrOrig.set(el, store); }
      if (!(a in store)) store[a] = val;
      el.setAttribute(a, EN[key]);
    }
  }

  function apply(root) {
    root = root || document;
    if (!root.querySelectorAll && !root.nodeType) return;
    // text nodes (skip script/style and editable content)
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
      acceptNode(n) {
        const p = n.parentElement;
        if (!p) return NodeFilter.FILTER_REJECT;
        if (/^(SCRIPT|STYLE|TEXTAREA|NOSCRIPT)$/i.test(p.tagName)) return NodeFilter.FILTER_REJECT;
        if (p.isContentEditable) return NodeFilter.FILTER_REJECT;
        return n.nodeValue && n.nodeValue.trim() ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT;
      },
    });
    const nodes = [];
    let n;
    while ((n = walker.nextNode())) nodes.push(n);
    for (const node of nodes) trText(node);

    const els = root.querySelectorAll ? root.querySelectorAll('[title],[placeholder],[aria-label]') : [];
    for (const el of els) trAttrs(el);
  }

  function setLang(pref) {
    const next = resolve(pref);
    if (next === lang) {
      apply(document);
      return next;
    }
    lang = next;
    document.documentElement.lang = lang === 'zh' ? 'zh-CN' : 'en';
    apply(document);
    window.dispatchEvent(new CustomEvent('languagechange', { detail: { lang } }));
    return lang;
  }

  function getLang() { return lang; }

  // Debug helper: list visible CJK text still in the DOM (for translation QA).
  window.__cjk = function () {
    const out = [];
    const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    let n;
    while ((n = w.nextNode())) {
      const p = n.parentElement;
      if (!p) continue;
      if (/^(SCRIPT|STYLE|TEXTAREA|NOSCRIPT)$/i.test(p.tagName)) continue;
      const s = norm(n.nodeValue);
      if (s && /\p{Script=Han}/u.test(s)) out.push(s);
    }
    return [...new Set(out)];
  };

  window.I18N = { t, apply, setLang, getLang, resolve, norm };
})();
