// ad-sweep GitHub Pages — Cyclorama Dawn v2.1.0
// Isolated-Target Execution Rack & Live Per-Target JSON Report Inspector.
// Dark (LX 263) default; Light (LX 512) toggle synced across rfs-theme and color-scheme.
(function () {
    'use strict';

    var root = document.documentElement;
    var still = window.matchMedia('(prefers-reduced-motion: reduce)');
    var MODULE_ORDER = ['target-info', 'shares', 'users', 'groups'];
    var MOCK_SECRET = 'LabPass123!';
    var STARTED_UNIX = 1776000000;

    // Mocked per-target fixtures matching exact ad-sweep src/report.rs & src/app.rs structures.
    var TARGET_FIXTURES = {
        '10.0.0.1': {
            target: '10.0.0.1',
            host: 'dc01.corp.local',
            authFail: false,
            credential: 'alice (password)',
            modules: {
                'target-info': {
                    duration_ms: 18,
                    stdout: 'SMB 10.0.0.1 445 DC01 [*] Windows Server 2022 Build 20348 (name:DC01) (domain:corp.local) (signing:True) (SMBv1:False)\nSMB 10.0.0.1 445 DC01 [+] corp.local\\alice:{{SECRET}}',
                    stderr: ''
                },
                'shares': {
                    duration_ms: 12,
                    stdout: 'SMB 10.0.0.1 445 DC01 [*] Enumerated shares: ADMIN$ (none), IPC$ (READ), NETLOGON (READ), SYSVOL (READ)',
                    stderr: ''
                },
                'users': {
                    duration_ms: 13,
                    stdout: 'SMB 10.0.0.1 445 DC01 [*] Enumerated 4 domain users: Administrator, alice, svc-backup, krbtgt',
                    stderr: ''
                },
                'groups': {
                    duration_ms: 11,
                    stdout: 'SMB 10.0.0.1 445 DC01 [*] Enumerated 3 domain groups: Domain Admins, Domain Users, Backup Operators',
                    stderr: ''
                }
            }
        },
        '10.0.0.2': {
            target: '10.0.0.2',
            host: 'fs01.corp.local',
            authFail: false,
            credential: 'alice (password)',
            modules: {
                'target-info': {
                    duration_ms: 15,
                    stdout: 'SMB 10.0.0.2 445 FS01 [*] Windows Server 2019 Build 17763 (name:FS01) (domain:corp.local) (signing:False) (SMBv1:False)\nSMB 10.0.0.2 445 FS01 [+] corp.local\\alice:{{SECRET}}',
                    stderr: ''
                },
                'shares': {
                    duration_ms: 14,
                    stdout: 'SMB 10.0.0.2 445 FS01 [*] Enumerated shares: IPC$ (READ), LAB-DROP (READ,WRITE), SYSVOL (READ)',
                    stderr: ''
                },
                'users': {
                    duration_ms: 11,
                    stdout: 'SMB 10.0.0.2 445 FS01 [*] Enumerated 3 accounts: Administrator, alice, fs-service',
                    stderr: ''
                },
                'groups': {
                    duration_ms: 9,
                    stdout: 'SMB 10.0.0.2 445 FS01 [*] Enumerated 2 local groups: Administrators, Remote Management Users',
                    stderr: ''
                }
            }
        },
        '10.0.0.3': {
            target: '10.0.0.3',
            host: 'sql01.corp.local',
            authFail: true,
            credential: 'alice (password)',
            failDuration: 19,
            failStdout: 'SMB 10.0.0.3 445 SQL01 [*] Windows Server 2022 Build 20348 (name:SQL01) (domain:corp.local) (signing:True) (SMBv1:False)\nSMB 10.0.0.3 445 SQL01 [-] corp.local\\alice:{{SECRET}} STATUS_LOGON_FAILURE',
            failStderr: 'NetExec reported an authentication failure'
        }
    };

    var TARGET_ORDER = ['10.0.0.1', '10.0.0.2', '10.0.0.3'];

    var state = {
        activeModules: ['target-info', 'shares', 'users', 'groups'],
        selectedTarget: '10.0.0.1',
        activeTab: 'json',
        failLimit: true,
        redact: true,
        sweeping: false
    };

    var sweepTimers = [];
    var toastTimer = null;
    var lastToastTrigger = null;

    // ---- Native <input type="checkbox" switch> fallback detection ----
    var hasNativeSwitch = typeof HTMLInputElement !== 'undefined' && ('switch' in HTMLInputElement.prototype);
    if (!hasNativeSwitch) {
        Array.prototype.slice.call(document.querySelectorAll('input[type="checkbox"][switch]')).forEach(function (el) {
            el.setAttribute('data-switch-fallback', '');
            el.setAttribute('role', 'switch');
            el.setAttribute('aria-checked', String(el.checked));
            el.addEventListener('change', function () {
                el.setAttribute('aria-checked', String(el.checked));
            });
        });
    }

    // ---- Theme: LX 263 Dark default; LX 512 Light opt-in + View Transition + storage sync ----
    var themeBtn = document.getElementById('theme');

    function isLight() {
        return root.dataset.theme === 'light';
    }

    function readStoredTheme() {
        try {
            return localStorage.getItem('rfs-theme') || localStorage.getItem('color-scheme');
        } catch (e) {
            return null;
        }
    }

    function syncThemeMeta() {
        var light = isLight();
        var mc = document.querySelector('meta[name="theme-color"]');
        if (mc) mc.content = light ? '#F5F7F9' : '#050507';
        var cs = document.querySelector('meta[name="color-scheme"]');
        if (cs) cs.content = light ? 'light' : 'dark';
        if (themeBtn) {
            themeBtn.setAttribute('aria-pressed', String(light));
            themeBtn.setAttribute('aria-label', light ? 'Switch to LX 263 dark theme' : 'Switch to LX 512 light theme');
        }
    }

    function applyTheme(next) {
        if (next === 'light' || next === 'dayshift') root.dataset.theme = 'light';
        else delete root.dataset.theme;
        syncThemeMeta();
    }

    if (themeBtn) {
        themeBtn.addEventListener('click', function () {
            var next = isLight() ? 'dark' : 'light';
            var commit = function () {
                applyTheme(next);
                try {
                    localStorage.setItem('rfs-theme', next);
                    localStorage.setItem('color-scheme', next);
                } catch (e) {}
            };
            if (!document.startViewTransition || still.matches) {
                commit();
                return;
            }
            var rect = themeBtn.getBoundingClientRect();
            var x = rect.left + rect.width / 2;
            var y = rect.top + rect.height / 2;
            var end = Math.hypot(Math.max(x, window.innerWidth - x), Math.max(y, window.innerHeight - y));
            var transition = document.startViewTransition(commit);
            var animated = transition.ready.then(function () {
                root.animate(
                    { clipPath: ['circle(0px at ' + x + 'px ' + y + 'px)', 'circle(' + end + 'px at ' + x + 'px ' + y + 'px)'] },
                    { duration: 520, easing: 'cubic-bezier(0.16, 1, 0.3, 1)', pseudoElement: '::view-transition-new(root)' }
                );
            });
            Promise.allSettled([animated, transition.updateCallbackDone, transition.finished]);
        });
    }

    window.addEventListener('storage', function (ev) {
        if (ev.key === 'rfs-theme' || ev.key === 'color-scheme' || ev.key === null) {
            applyTheme(ev.newValue);
        }
    });

    var initialTheme = readStoredTheme();
    if (initialTheme) applyTheme(initialTheme);
    else syncThemeMeta();

    // ---- Non-blocking Toast Notifications (popover="manual" + ariaNotify + focus-safe timeout) ----
    var toastEl = document.getElementById('rfs-toast');
    var toastBody = document.getElementById('rfs-toast-body');
    var toastClose = document.getElementById('rfs-toast-close');
    var liveRegion = document.getElementById('rfs-live-region');

    function isToastOpen() {
        if (!toastEl) return false;
        try {
            return toastEl.matches(':popover-open') || toastEl.classList.contains(':popover-open');
        } catch (e) {
            return toastEl.classList.contains(':popover-open');
        }
    }

    function hideToast(restoreFocus) {
        if (!toastEl) return;
        clearTimeout(toastTimer);
        var wasFocused = toastEl.contains(document.activeElement);
        try {
            if (typeof toastEl.hidePopover === 'function' && toastEl.matches(':popover-open')) {
                toastEl.hidePopover();
            }
        } catch (e) {}
        toastEl.classList.remove(':popover-open');
        if ((restoreFocus || wasFocused) && lastToastTrigger && typeof lastToastTrigger.focus === 'function') {
            lastToastTrigger.focus();
        }
    }

    function scheduleToastDismiss() {
        clearTimeout(toastTimer);
        toastTimer = setTimeout(function () {
            if (toastEl && toastEl.contains(document.activeElement)) return;
            hideToast(false);
        }, 2800);
    }

    function showToast(msg, kind, trigger) {
        if (!toastEl || !toastBody) return;
        var tone = kind || 'ok';
        var tag = tone === 'fail' ? '[x]' : tone === 'warn' ? '[!]' : tone === 'info' ? '[i]' : '[ok]';
        lastToastTrigger = trigger || document.activeElement;
        toastEl.className = 'rfs-toast is-' + tone;
        toastBody.textContent = '';
        var kSpan = document.createElement('span');
        kSpan.className = 'k';
        kSpan.textContent = tag;
        toastBody.appendChild(kSpan);
        toastBody.appendChild(document.createTextNode(' ' + msg));

        clearTimeout(toastTimer);
        try {
            if (typeof toastEl.showPopover === 'function') {
                if (toastEl.matches(':popover-open')) toastEl.hidePopover();
                toastEl.showPopover();
            } else {
                toastEl.classList.add(':popover-open');
            }
        } catch (e) {
            toastEl.classList.add(':popover-open');
        }

        var announcement = tag + ' ' + msg;
        if (typeof navigator.ariaNotify === 'function') {
            try {
                navigator.ariaNotify(announcement, { priority: 'normal' });
            } catch (e) {}
        } else if (liveRegion) {
            liveRegion.textContent = '';
            setTimeout(function () { liveRegion.textContent = announcement; }, 20);
        }

        scheduleToastDismiss();
    }

    if (toastEl) {
        toastEl.addEventListener('focusout', function () {
            if (isToastOpen()) scheduleToastDismiss();
        });
    }
    if (toastClose) {
        toastClose.addEventListener('click', function () {
            hideToast(true);
        });
    }

    // ---- Clipboard helper ----
    function copyText(text, successMsg, triggerBtn) {
        if (!navigator.clipboard || !navigator.clipboard.writeText) {
            showToast('Clipboard API unavailable in this browser; select text manually.', 'warn', triggerBtn);
            return;
        }
        navigator.clipboard.writeText(text).then(function () {
            showToast(successMsg, 'ok', triggerBtn);
        }, function () {
            showToast('Clipboard write blocked; select text manually.', 'fail', triggerBtn);
        });
    }

    // Static copy buttons (hero install card)
    Array.prototype.slice.call(document.querySelectorAll('[data-copy]')).forEach(function (btn) {
        btn.addEventListener('click', function () {
            copyText(btn.dataset.copy, 'Install commands copied to clipboard.', btn);
        });
    });

    // ---- Model builders matching real ad-sweep src/report.rs & src/console.rs ----
    function applyRedaction(text) {
        return text.replace(/\{\{SECRET\}\}/g, state.redact ? '[REDACTED]' : MOCK_SECRET);
    }

    function buildTargetReport(ip) {
        var fx = TARGET_FIXTURES[ip];
        var mods = [];
        var totalMs = 0;

        if (!fx.authFail) {
            state.activeModules.forEach(function (modName) {
                var m = fx.modules[modName];
                totalMs += m.duration_ms;
                mods.push({
                    module: modName,
                    credential: fx.credential,
                    status: 'success',
                    exit_code: 0,
                    duration_ms: m.duration_ms,
                    stdout: applyRedaction(m.stdout),
                    stderr: applyRedaction(m.stderr)
                });
            });
            return {
                target: fx.target,
                status: 'success',
                duration_ms: totalMs,
                successful_credentials: 1,
                modules: mods,
                error: null
            };
        }

        // Auth-failure lane (10.0.0.3): first selected module fails with STATUS_LOGON_FAILURE,
        // remaining modules are skipped cleanly with exact src/app.rs reason string.
        totalMs = fx.failDuration;
        var skipReason = state.failLimit
            ? 'skipped because the scan-wide authentication failure limit was reached'
            : 'skipped after an earlier module failed for this credential';

        state.activeModules.forEach(function (modName, idx) {
            if (idx === 0) {
                mods.push({
                    module: modName,
                    credential: fx.credential,
                    status: 'failed',
                    exit_code: 0,
                    duration_ms: fx.failDuration,
                    stdout: applyRedaction(fx.failStdout),
                    stderr: fx.failStderr
                });
            } else {
                mods.push({
                    module: modName,
                    credential: fx.credential,
                    status: 'skipped',
                    exit_code: null,
                    duration_ms: 0,
                    stdout: '',
                    stderr: skipReason
                });
            }
        });

        return {
            target: fx.target,
            status: 'failed',
            duration_ms: totalMs,
            successful_credentials: 0,
            modules: mods,
            error: state.failLimit
                ? 'no credential completed all selected modules; the scan-wide authentication failure limit was reached'
                : 'no credential completed all selected modules'
        };
    }

    function buildFullScanReport() {
        var targets = TARGET_ORDER.map(buildTargetReport);
        var duration = targets.reduce(function (sum, t) { return sum + t.duration_ms; }, 0);
        return {
            schema_version: 1,
            tool: 'ad-sweep',
            version: '0.1.0',
            started_unix: STARTED_UNIX,
            duration_ms: duration,
            status: 'failed',
            targets: targets
        };
    }

    function buildTargetJsonPayload(ip) {
        var targetReport = buildTargetReport(ip);
        return {
            schema_version: 1,
            tool: 'ad-sweep',
            version: '0.1.0',
            started_unix: STARTED_UNIX,
            duration_ms: targetReport.duration_ms,
            status: targetReport.status,
            targets: [targetReport]
        };
    }

    function buildCliCommandText() {
        var parts = [
            'ad-sweep',
            '10.0.0.1-3',
            '-C',
            'credentials.txt',
            '-d',
            'corp.local',
            '--module',
            state.activeModules.join(',')
        ];
        if (state.failLimit) {
            parts.push('--fail-limit', '1');
        }
        parts.push('--output', 'results.json');
        return parts.join(' ');
    }

    function buildConsoleReportText(scanReport) {
        var lines = [];
        lines.push('[i] ad-sweep v' + scanReport.version + ' · ' + scanReport.targets.length + ' target(s)');
        scanReport.targets.forEach(function (t) {
            var tPrefix = t.status === 'success' ? '[ok]' : (t.status === 'partial' || t.status === 'cancelled') ? '[!]' : '[x]';
            lines.push(tPrefix + ' ' + t.target + ' · ' + t.duration_ms + ' ms');
            if (t.error) {
                lines.push('[x] ' + t.error);
            }
            t.modules.forEach(function (m) {
                var mPrefix = m.status === 'success' ? '[ok]' : (m.status === 'skipped' || m.status === 'cancelled') ? '[!]' : '[x]';
                lines.push(mPrefix + ' ' + t.target + ' · ' + m.module + ' · ' + m.credential + ' · ' + m.status + ' · ' + m.duration_ms + ' ms');
                [m.stdout, m.stderr].forEach(function (block) {
                    if (block && block.trim()) {
                        block.split('\n').forEach(function (line) {
                            lines.push('[i] ' + line);
                        });
                    }
                });
            });
        });
        var finalLine = scanReport.status === 'success'
            ? '[ok] scan completed'
            : scanReport.status === 'partial'
                ? '[!] scan completed with partial results'
                : '[x] scan failed or was incomplete';
        lines.push(finalLine);
        lines.push('[ok] report written to results.json');
        return lines.join('\n');
    }

    // ---- Safe DOM Syntax Highlighters (no innerHTML injection of raw strings) ----
    function makeSpan(cls, text) {
        var el = document.createElement('span');
        el.className = cls;
        el.textContent = text;
        return el;
    }

    function appendHighlightedString(parent, rawJsonString) {
        // Highlight [REDACTED] or unredacted mock secret inside JSON string literals.
        var token = state.redact ? '[REDACTED]' : MOCK_SECRET;
        var tokenClass = state.redact ? 'rfs-tok-kw' : 'rfs-tok-del';
        var idx = rawJsonString.indexOf(token);
        if (idx === -1) {
            parent.appendChild(makeSpan('rfs-tok-str', rawJsonString));
            return;
        }
        var cursor = 0;
        while (idx !== -1) {
            if (idx > cursor) {
                parent.appendChild(makeSpan('rfs-tok-str', rawJsonString.slice(cursor, idx)));
            }
            parent.appendChild(makeSpan(tokenClass, token));
            cursor = idx + token.length;
            idx = rawJsonString.indexOf(token, cursor);
        }
        if (cursor < rawJsonString.length) {
            parent.appendChild(makeSpan('rfs-tok-str', rawJsonString.slice(cursor)));
        }
    }

    function renderHighlightedJson(preEl, obj) {
        var json = JSON.stringify(obj, null, 2);
        var code = document.createElement('code');
        var tokenRe = /("(?:\\u[a-fA-F0-9]{4}|\\[^u]|[^\\"])*"(\s*:)?|\b(?:true|false|null)\b|-?\d+(?:\.\d*)?(?:[eE][+\-]?\d+)?)/g;
        var last = 0;
        var match;
        while ((match = tokenRe.exec(json)) !== null) {
            if (match.index > last) {
                code.appendChild(document.createTextNode(json.slice(last, match.index)));
            }
            var tok = match[0];
            if (/^"/.test(tok)) {
                if (/:$/.test(tok)) {
                    var colonIdx = tok.lastIndexOf(':');
                    code.appendChild(makeSpan('rfs-tok-kw', tok.slice(0, colonIdx)));
                    code.appendChild(document.createTextNode(tok.slice(colonIdx)));
                } else if (tok === '"failed"') {
                    code.appendChild(makeSpan('rfs-tok-del', tok));
                } else if (tok === '"success"') {
                    code.appendChild(makeSpan('rfs-tok-add', tok));
                } else {
                    appendHighlightedString(code, tok);
                }
            } else {
                code.appendChild(makeSpan('rfs-tok-num', tok));
            }
            last = tokenRe.lastIndex;
        }
        if (last < json.length) {
            code.appendChild(document.createTextNode(json.slice(last)));
        }
        preEl.textContent = '';
        preEl.appendChild(code);
    }

    function renderHighlightedCliCommand(preEl) {
        var code = document.createElement('code');
        code.appendChild(makeSpan('rfs-tok-fn', '$ '));
        code.appendChild(makeSpan('rfs-tok-kw', 'ad-sweep'));
        code.appendChild(document.createTextNode(' '));
        code.appendChild(makeSpan('rfs-tok-num', '10.0.0.1-3'));
        code.appendChild(document.createTextNode(' -C '));
        code.appendChild(makeSpan('rfs-tok-str', 'credentials.txt'));
        code.appendChild(document.createTextNode(' -d '));
        code.appendChild(makeSpan('rfs-tok-str', 'corp.local'));
        code.appendChild(document.createTextNode(' --module '));
        code.appendChild(makeSpan('rfs-tok-fn', state.activeModules.join(',')));
        if (state.failLimit) {
            code.appendChild(document.createTextNode(' --fail-limit '));
            code.appendChild(makeSpan('rfs-tok-num', '1'));
        }
        code.appendChild(document.createTextNode(' --output '));
        code.appendChild(makeSpan('rfs-tok-str', 'results.json'));
        preEl.textContent = '';
        preEl.appendChild(code);
    }

    function renderHighlightedConsole(preEl, text) {
        var code = document.createElement('code');
        var lines = text.split('\n');
        var secretToken = state.redact ? '[REDACTED]' : MOCK_SECRET;
        var secretCls = state.redact ? 'rfs-tok-kw' : 'rfs-tok-del';

        lines.forEach(function (line, i) {
            var prefixMatch = /^(\[(?:ok|i|!|x)\])(\s+)(.*)$/.exec(line);
            if (prefixMatch) {
                var tag = prefixMatch[1];
                var body = prefixMatch[3];
                var cls = tag === '[ok]' ? 'rfs-tok-add' : tag === '[i]' ? 'rfs-tok-kw' : tag === '[!]' ? 'rfs-tok-str' : 'rfs-tok-del';
                code.appendChild(makeSpan(cls, tag));
                code.appendChild(document.createTextNode(prefixMatch[2]));

                var secIdx = body.indexOf(secretToken);
                if (secIdx !== -1) {
                    code.appendChild(document.createTextNode(body.slice(0, secIdx)));
                    code.appendChild(makeSpan(secretCls, secretToken));
                    code.appendChild(document.createTextNode(body.slice(secIdx + secretToken.length)));
                } else {
                    code.appendChild(document.createTextNode(body));
                }
            } else {
                code.appendChild(document.createTextNode(line));
            }
            if (i < lines.length - 1) code.appendChild(document.createTextNode('\n'));
        });

        preEl.textContent = '';
        preEl.appendChild(code);
    }

    // ---- UI DOM References ----
    var modButtons = Array.prototype.slice.call(document.querySelectorAll('.mod-chip'));
    var laneButtons = Array.prototype.slice.call(document.querySelectorAll('.lane-card'));
    var failLimitInput = document.getElementById('ctl-fail-limit');
    var redactInput = document.getElementById('ctl-redact');
    var runSweepBtn = document.getElementById('btn-run-sweep');
    var sweepProgress = document.getElementById('sweep-progress');
    var sweepStatusBadge = document.getElementById('sweep-status-badge');
    var liveCliPre = document.getElementById('live-cli-cmd');
    var copyCmdBtn = document.getElementById('btn-copy-cmd');
    var jsonOutput = document.getElementById('json-output');
    var cliOutput = document.getElementById('cli-output');
    var tabJson = document.getElementById('tab-json');
    var tabCli = document.getElementById('tab-cli');
    var tabJsonLabel = document.getElementById('tab-json-label');
    var jsonFileBadge = document.getElementById('json-file-badge');
    var jsonMetaText = document.getElementById('json-meta-text');
    var panelJson = document.getElementById('panel-json');
    var panelCli = document.getElementById('panel-cli');
    var copyInspectorBtn = document.getElementById('btn-copy-inspector');
    var copyInspectorLabel = document.getElementById('copy-inspector-label');

    function updateLaneSummaries() {
        var modCount = state.activeModules.length;
        ['10.0.0.1', '10.0.0.2'].forEach(function (ip) {
            var report = buildTargetReport(ip);
            var badge = document.querySelector('[data-lane-badge="' + ip + '"]');
            var countEl = document.querySelector('[data-lane-count="' + ip + '"]');
            if (badge && !state.sweeping) {
                badge.className = 'rfs-badge b-ok lane-status';
                badge.textContent = '';
                badge.appendChild(makeSpan('k', '[ok]'));
                badge.appendChild(document.createTextNode(' ' + report.duration_ms + ' ms'));
            }
            if (countEl) {
                countEl.textContent = modCount + '/' + modCount + ' module' + (modCount === 1 ? '' : 's') + ' ok';
            }
        });

        var lane3Badge = document.querySelector('[data-lane-badge="10.0.0.3"]');
        var lane3Desc = document.querySelector('[data-lane-desc="10.0.0.3"]');
        var lane3Skip = document.querySelector('[data-lane-skip="10.0.0.3"]');
        var skippedCount = Math.max(0, modCount - 1);

        if (lane3Badge && !state.sweeping) {
            lane3Badge.className = 'rfs-badge b-fail lane-status';
            lane3Badge.textContent = '';
            lane3Badge.appendChild(makeSpan('k', state.failLimit ? '[halt]' : '[x]'));
            lane3Badge.appendChild(document.createTextNode(state.failLimit ? ' fail-limit' : ' failed'));
        }
        if (lane3Desc) {
            lane3Desc.textContent = state.failLimit
                ? 'STATUS_LOGON_FAILURE triggers --fail-limit 1 halt; lanes 01 and 02 stay intact'
                : 'STATUS_LOGON_FAILURE fails first module; remaining modules skipped for alice';
        }
        if (lane3Skip) {
            lane3Skip.textContent = '1 failed · ' + skippedCount + ' skipped';
        }

        if (sweepStatusBadge && !state.sweeping) {
            sweepStatusBadge.className = 'rfs-badge b-warn';
            sweepStatusBadge.textContent = '';
            sweepStatusBadge.appendChild(makeSpan('k', '[!]'));
            sweepStatusBadge.appendChild(document.createTextNode(
                state.failLimit
                    ? ' 2/3 targets ok · 10.0.0.3 halted by --fail-limit 1'
                    : ' 2/3 targets ok · 10.0.0.3 failed auth'
            ));
        }
    }

    function renderWorkbench() {
        // Sync module chips
        modButtons.forEach(function (btn) {
            var active = state.activeModules.indexOf(btn.dataset.module) !== -1;
            btn.setAttribute('aria-pressed', String(active));
            var k = btn.querySelector('.k');
            if (k) k.textContent = active ? '[on]' : '[off]';
        });

        // Sync lane selection
        laneButtons.forEach(function (btn) {
            btn.setAttribute('aria-pressed', String(btn.dataset.lane === state.selectedTarget));
        });

        updateLaneSummaries();

        // Update live CLI command
        if (liveCliPre) renderHighlightedCliCommand(liveCliPre);

        // Update tab labels & metadata
        if (tabJsonLabel) tabJsonLabel.textContent = state.selectedTarget + '/results.json';
        if (jsonFileBadge) jsonFileBadge.textContent = state.selectedTarget + ' · ' + TARGET_FIXTURES[state.selectedTarget].host;
        if (jsonMetaText) {
            jsonMetaText.textContent = 'schema_version 1 · ' + (state.redact ? '[REDACTED] active' : 'raw lab preview');
        }

        // Render JSON inspector
        var payload = buildTargetJsonPayload(state.selectedTarget);
        if (jsonOutput) renderHighlightedJson(jsonOutput, payload);

        // Render verbatim CLI summary for all 3 targets
        var fullReport = buildFullScanReport();
        if (cliOutput) renderHighlightedConsole(cliOutput, buildConsoleReportText(fullReport));

        if (copyInspectorLabel) {
            copyInspectorLabel.textContent = state.activeTab === 'json' ? 'Copy JSON' : 'Copy Output';
        }
    }

    // ---- Module Toggle Handlers ----
    modButtons.forEach(function (btn) {
        btn.addEventListener('click', function () {
            var mod = btn.dataset.module;
            var idx = state.activeModules.indexOf(mod);
            if (idx !== -1) {
                if (state.activeModules.length <= 1) {
                    showToast('At least one SMB module must stay selected.', 'warn', btn);
                    return;
                }
                state.activeModules.splice(idx, 1);
            } else {
                state.activeModules.push(mod);
                state.activeModules.sort(function (a, b) {
                    return MODULE_ORDER.indexOf(a) - MODULE_ORDER.indexOf(b);
                });
            }
            renderWorkbench();
        });
    });

    // ---- Lane Selection Handlers ----
    laneButtons.forEach(function (btn) {
        btn.addEventListener('click', function () {
            state.selectedTarget = btn.dataset.lane;
            renderWorkbench();
        });
    });

    // ---- Switch Handlers ----
    if (failLimitInput) {
        failLimitInput.addEventListener('change', function () {
            state.failLimit = failLimitInput.checked;
            renderWorkbench();
        });
    }
    if (redactInput) {
        redactInput.addEventListener('change', function () {
            state.redact = redactInput.checked;
            renderWorkbench();
        });
    }

    // ---- Accessible Tabs (focusgroup + fallback roving tabindex + beforematch find-in-page) ----
    var tabs = [tabJson, tabCli].filter(Boolean);
    var panels = { json: panelJson, cli: panelCli };
    var hasFocusgroup = typeof HTMLElement !== 'undefined' && Object.hasOwn(HTMLElement.prototype, 'focusGroup');

    function selectTab(nextKey, moveFocus) {
        state.activeTab = nextKey;
        tabs.forEach(function (tab) {
            var key = tab.id === 'tab-json' ? 'json' : 'cli';
            var active = key === nextKey;
            tab.setAttribute('aria-selected', String(active));
            tab.toggleAttribute('focusgroupstart', active);
            if (!hasFocusgroup) {
                tab.tabIndex = active ? 0 : -1;
            }
            if (active && moveFocus) {
                tab.focus();
            }
        });

        Object.keys(panels).forEach(function (key) {
            var panel = panels[key];
            if (!panel) return;
            if (key === nextKey) {
                panel.removeAttribute('hidden');
            } else {
                panel.hidden = 'until-found';
            }
        });

        var activeTabEl = nextKey === 'json' ? tabJson : tabCli;
        if (activeTabEl && typeof activeTabEl.scrollIntoView === 'function') {
            try {
                activeTabEl.scrollIntoView({ block: 'nearest', inline: 'nearest', container: 'nearest' });
            } catch (e) {
                activeTabEl.scrollIntoView({ block: 'nearest', inline: 'nearest' });
            }
        }

        if (copyInspectorLabel) {
            copyInspectorLabel.textContent = nextKey === 'json' ? 'Copy JSON' : 'Copy Output';
        }
    }

    tabs.forEach(function (tab, index) {
        var key = tab.id === 'tab-json' ? 'json' : 'cli';
        if (!hasFocusgroup) {
            tab.tabIndex = key === state.activeTab ? 0 : -1;
        }
        tab.addEventListener('click', function () {
            selectTab(key, false);
        });
        tab.addEventListener('focus', function () {
            if (state.activeTab !== key) selectTab(key, false);
        });
        if (!hasFocusgroup) {
            tab.addEventListener('keydown', function (ev) {
                var targetIndex = null;
                if (ev.key === 'ArrowRight') targetIndex = (index + 1) % tabs.length;
                else if (ev.key === 'ArrowLeft') targetIndex = (index - 1 + tabs.length) % tabs.length;
                else if (ev.key === 'Home') targetIndex = 0;
                else if (ev.key === 'End') targetIndex = tabs.length - 1;
                if (targetIndex !== null) {
                    ev.preventDefault();
                    var nextKey = tabs[targetIndex].id === 'tab-json' ? 'json' : 'cli';
                    selectTab(nextKey, true);
                }
            });
        }
    });

    Object.keys(panels).forEach(function (key) {
        if (!panels[key]) return;
        panels[key].addEventListener('beforematch', function () {
            selectTab(key, false);
        });
    });

    // ---- Dynamic Copy Buttons ----
    if (copyCmdBtn) {
        copyCmdBtn.addEventListener('click', function () {
            copyText(buildCliCommandText(), 'Generated ad-sweep command copied.', copyCmdBtn);
        });
    }

    if (copyInspectorBtn) {
        copyInspectorBtn.addEventListener('click', function () {
            if (state.activeTab === 'json') {
                var text = JSON.stringify(buildTargetJsonPayload(state.selectedTarget), null, 2);
                copyText(text, state.selectedTarget + '/results.json copied to clipboard.', copyInspectorBtn);
            } else {
                var cliText = buildConsoleReportText(buildFullScanReport());
                copyText(cliText, 'CLI summary output copied to clipboard.', copyInspectorBtn);
            }
        });
    }

    // ---- Sequential Isolated Sweep Simulation (reduced-motion safe) ----
    function clearSweepTimers() {
        sweepTimers.forEach(clearTimeout);
        sweepTimers = [];
    }

    function setLaneBadge(ip, toneClass, tag, label) {
        var badge = document.querySelector('[data-lane-badge="' + ip + '"]');
        if (!badge) return;
        badge.className = 'rfs-badge ' + toneClass + ' lane-status';
        badge.textContent = '';
        badge.appendChild(makeSpan('k', tag));
        badge.appendChild(document.createTextNode(' ' + label));
    }

    function runIsolatedSweep() {
        clearSweepTimers();
        state.sweeping = true;

        if (still.matches) {
            state.sweeping = false;
            state.selectedTarget = '10.0.0.3';
            if (sweepProgress) sweepProgress.value = 3;
            renderWorkbench();
            showToast(
                state.failLimit
                    ? 'Isolated sweep finished: 2 targets ok, 10.0.0.3 halted at --fail-limit 1.'
                    : 'Isolated sweep finished: 2 targets ok, 10.0.0.3 auth failed.',
                'info',
                runSweepBtn
            );
            return;
        }

        if (runSweepBtn) runSweepBtn.disabled = true;
        if (sweepProgress) sweepProgress.value = 0;

        laneButtons.forEach(function (btn) {
            btn.classList.remove('is-running');
            setLaneBadge(btn.dataset.lane, 'b-steel', '[wait]', 'queued');
        });

        if (sweepStatusBadge) {
            sweepStatusBadge.className = 'rfs-badge b-steel';
            sweepStatusBadge.textContent = '';
            sweepStatusBadge.appendChild(makeSpan('k', '[i]'));
            sweepStatusBadge.appendChild(document.createTextNode(' running sequential isolated sweep...'));
        }

        TARGET_ORDER.forEach(function (ip, idx) {
            var startDelay = idx * 520;
            var finishDelay = startDelay + 380;

            sweepTimers.push(setTimeout(function () {
                laneButtons.forEach(function (b) { b.classList.toggle('is-running', b.dataset.lane === ip); });
                setLaneBadge(ip, 'b-beacon', '[run]', 'nxc smb');
                state.selectedTarget = ip;
                renderWorkbench();
            }, startDelay));

            sweepTimers.push(setTimeout(function () {
                laneButtons.forEach(function (b) {
                    if (b.dataset.lane === ip) b.classList.remove('is-running');
                });
                var rep = buildTargetReport(ip);
                if (rep.status === 'success') {
                    setLaneBadge(ip, 'b-ok', '[ok]', rep.duration_ms + ' ms');
                } else {
                    setLaneBadge(ip, 'b-fail', state.failLimit ? '[halt]' : '[x]', state.failLimit ? 'fail-limit' : 'failed');
                }
                if (sweepProgress) sweepProgress.value = idx + 1;

                if (idx === TARGET_ORDER.length - 1) {
                    state.sweeping = false;
                    if (runSweepBtn) runSweepBtn.disabled = false;
                    renderWorkbench();
                    showToast(
                        state.failLimit
                            ? 'Sweep finished: 10.0.0.1 & 10.0.0.2 ok; 10.0.0.3 halted cleanly.'
                            : 'Sweep finished: 10.0.0.1 & 10.0.0.2 ok; 10.0.0.3 failed auth.',
                        'ok',
                        runSweepBtn
                    );
                }
            }, finishDelay));
        });
    }

    if (runSweepBtn) {
        runSweepBtn.addEventListener('click', runIsolatedSweep);
    }

    // Initial render
    renderWorkbench();
})();
