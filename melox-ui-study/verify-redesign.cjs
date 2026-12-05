const { chromium } = require('/Users/lumin/.dsh/profiles/desktop/node_modules/playwright-core');
const path = require('path');

const FILE = 'file://' + path.resolve(__dirname, 'musea-redesign-green.html');
const OUT = path.resolve(__dirname, 'redesign-shots');

const results = [];
function check(name, ok, detail) {
  results.push({ name, ok, detail });
  console.log((ok ? 'PASS ' : 'FAIL ') + name + (detail ? ' :: ' + detail : ''));
}

(async () => {
  const browser = await chromium.launch({
    executablePath: '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
    headless: true,
  });
  const ctx = await browser.newContext({ viewport: { width: 1500, height: 950 } });
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', e => errors.push('pageerror: ' + e.message));
  page.on('console', m => { if (m.type() === 'error') errors.push('console: ' + m.text()); });

  await page.addInitScript(() => { try { if (!sessionStorage.getItem('__cleared')) { localStorage.removeItem('musea-redesign'); sessionStorage.setItem('__cleared','1'); } } catch (e) {} });
  await page.goto(FILE);
  await page.waitForTimeout(500);

  // 1. 初始渲染
  check('首页渲染 1 张主推和 4 张次卡', await page.locator('.hero.featured').count() === 1 && await page.locator('.hero.tile').count() === 4);
  check('曲目行 10 条', await page.locator('#homeTracks .trow').count() === 10);
  check('侧栏歌单 6 个', await page.locator('#sidePlaylists .pl-item').count() === 6);
  check('播放胶囊可见', await page.locator('#playerbar').isVisible());

  // 2. 播放 / 暂停 / 进度
  await page.click('#pbPlay');
  await page.waitForTimeout(1600);
  const t1 = await page.textContent('#pbCur');
  check('播放后进度前进', t1 !== '0:00', t1);
  check('播放态 body 无 paused', !(await page.evaluate(() => document.body.classList.contains('paused'))));
  await page.click('#pbPlay');
  await page.waitForTimeout(1200);
  const t2 = await page.textContent('#pbCur');
  await page.waitForTimeout(1100);
  const t3 = await page.textContent('#pbCur');
  check('暂停后进度停止', t2 === t3, t2 + ' -> ' + t3);

  // 3. 拖动进度条 seek
  const bar = await page.locator('#pbBar').boundingBox();
  await page.mouse.move(bar.x + bar.width * 0.5, bar.y + bar.height / 2);
  await page.mouse.down();
  await page.mouse.move(bar.x + bar.width * 0.75, bar.y + bar.height / 2, { steps: 8 });
  await page.mouse.up();
  await page.waitForTimeout(200);
  const seekTxt = await page.textContent('#pbCur');
  const secs = parseInt(seekTxt.split(':')[0]) * 60 + parseInt(seekTxt.split(':')[1]);
  check('拖动 seek 到 ~75%', secs > 150 && secs < 210, seekTxt);

  // 4. 下一首 / 上一首
  const before = await page.textContent('#pbTitle');
  await page.click('#pbNext');
  await page.waitForTimeout(200);
  const after = await page.textContent('#pbTitle');
  check('下一首切换曲目', before !== after, before + ' -> ' + after);
  await page.click('#pbPrev');
  await page.waitForTimeout(200);
  check('上一首回到原曲目', (await page.textContent('#pbTitle')) === before);

  // 5. 收藏
  const favBefore = parseInt(await page.textContent('#favCount'));
  await page.click('#pbLike');
  await page.waitForTimeout(200);
  const favAfter = parseInt(await page.textContent('#favCount'));
  check('红心增减收藏计数', Math.abs(favAfter - favBefore) === 1, favBefore + ' -> ' + favAfter);
  await page.click('#pbLike');
  await page.waitForTimeout(150);
  check('再次点击还原', parseInt(await page.textContent('#favCount')) === favBefore);

  // 6. 队列面板 + 移除 + 撤销
  await page.click('#pbQueue');
  await page.waitForTimeout(500);
  check('队列面板打开', await page.locator('#sidepanel.open').count() === 1);
  check('主区让位 panel-open', await page.locator('.main.panel-open').count() === 1);
  const qn = await page.locator('#spQueue .qrow').count();
  await page.locator('#spQueue .qrow').nth(3).hover();
  await page.locator('#spQueue .qrow').nth(3).locator('.x').click();
  await page.waitForTimeout(300);
  check('队列移除生效', (await page.locator('#spQueue .qrow').count()) === qn - 1);
  await page.locator('.toast button', { hasText: '撤销' }).last().click();
  await page.waitForTimeout(300);
  check('撤销恢复队列', (await page.locator('#spQueue .qrow').count()) === qn);

  // 7. 队列拖拽排序
  const firstTitle = await page.locator('#spQueue .qrow').first().locator('.t').textContent();
  const src = await page.locator('#spQueue .qrow').nth(0).boundingBox();
  const dst = await page.locator('#spQueue .qrow').nth(4).boundingBox();
  await page.mouse.move(src.x + 40, src.y + src.height / 2);
  await page.mouse.down();
  await page.mouse.move(dst.x + 40, dst.y + dst.height / 2, { steps: 12 });
  await page.mouse.up();
  await page.waitForTimeout(400);
  const newFirst = await page.locator('#spQueue .qrow').first().locator('.t').textContent();
  check('拖拽排序改变顺序', firstTitle !== newFirst, firstTitle + ' -> ' + newFirst);

  // 8. 歌词面板 + 点击歌词跳转
  await page.click('#pbLyric');
  await page.waitForTimeout(500);
  check('歌词面板宽度 360', Math.round((await page.locator('#sidepanel').boundingBox()).width) === 360);
  const lines = await page.locator('#lyricList .lyr').count();
  check('歌词行数 > 5', lines > 5, String(lines));
  await page.locator('#lyricList .lyr').nth(5).click();
  await page.waitForTimeout(400);
  check('点击歌词高亮该行', await page.locator('#lyricList .lyr').nth(5).evaluate(el => el.classList.contains('on')));
  await page.click('#lyrPlus'); await page.click('#lyrPlus');
  await page.waitForTimeout(200);
  check('歌词字号步进', (await page.textContent('#lyrSizeVal')) === '17px', await page.textContent('#lyrSizeVal'));
  await page.click('#spClose');
  await page.waitForTimeout(400);
  check('面板关闭并复位', await page.locator('.main.panel-open').count() === 0);

  // 9. 设置：外观实时生效
  await page.click('#openSettings');
  await page.waitForTimeout(400);
  check('设置 8 个分区', await page.locator('#setRail .set-nav').count() === 8);
  await page.click('[data-set="look"]');
  await page.waitForTimeout(300);
  const rBefore = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--r-card').trim());
  await page.locator('[data-range="radius"]').fill('26');
  await page.waitForTimeout(250);
  const rAfter = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--r-card').trim());
  check('圆角滑杆实时生效', rBefore !== rAfter && rAfter === '32px', rBefore + ' -> ' + rAfter);
  await page.locator('[data-range="sidebarW"]').fill('260');
  await page.waitForTimeout(250);
  check('侧栏宽度实时生效', (await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--sidebar-w').trim())) === '260px');
  await page.click('[data-theme-set="dusk"]');
  await page.waitForTimeout(300);
  check('主题切换 dusk', (await page.evaluate(() => document.body.dataset.theme)) === 'dusk');
  await page.screenshot({ path: path.join(OUT, '20-dusk-live.png') });
  await page.click('[data-theme-set="mint"]');
  await page.locator('[data-range="radius"]').fill('16');
  await page.locator('[data-range="sidebarW"]').fill('216');
  await page.waitForTimeout(250);
  await page.click('[data-toggle="compact"]');
  await page.waitForTimeout(250);
  check('紧凑密度类名生效', await page.evaluate(() => document.body.classList.contains('compact')));
  await page.click('[data-toggle="compact"]');
  await page.click('[data-set="storage"]');
  await page.waitForTimeout(300);
  await page.click('#clearCache');
  await page.waitForTimeout(300);
  check('清理缓存归零', (await page.textContent('#uAudio')).startsWith('0 MB'));
  await page.locator('.toast button', { hasText: '撤销' }).last().click();
  await page.waitForTimeout(300);
  check('缓存清理可撤销', (await page.textContent('#uAudio')).startsWith('1.24'));
  await page.click('[data-set="keys"]');
  await page.waitForTimeout(250);
  check('快捷键表 11 行', await page.locator('.keys tr').count() === 11);
  await page.keyboard.press('Escape');
  await page.waitForTimeout(300);
  check('Esc 关闭设置', await page.locator('#settingsModal.on').count() === 0);

  // 10. 搜索
  await page.fill('#sideSearch', '洛天依');
  await page.waitForTimeout(1200);
  check('搜索切到搜索页', await page.locator('#view-search.on').count() === 1);
  const hits = await page.locator('#searchResults .trow').count();
  check('搜索命中洛天依 5 首', hits === 5, String(hits));
  check('最近搜索已记录', (await page.locator('#recentChips .chip').count()) > 0);
  await page.click('#searchChips [data-filter="artist"]');
  await page.waitForTimeout(300);
  check('歌手筛选生效', await page.locator('#searchResults [data-artist]').count() === 1);
  await page.fill('#sideSearch', 'zzzz-none');
  await page.waitForTimeout(400);
  check('无结果空状态', await page.locator('#searchResults .empty').count() === 1);
  await page.fill('#sideSearch', '');
  await page.waitForTimeout(300);

  // 11. 歌单详情 + 空歌单
  await page.click('[data-page="library"]');
  await page.waitForTimeout(400);
  check('歌单网格 6 + 新建', await page.locator('#plGrid .pl-card').count() === 6);
  await page.locator('#plGrid .pl-card').first().click();
  await page.waitForTimeout(400);
  check('进入歌单详情', await page.locator('#view-playlist.on').count() === 1);
  check('歌单曲目 5 首', await page.locator('#plTracks .trow').count() === 5);
  await page.click('#plPlayAll');
  await page.waitForTimeout(400);
  check('歌单播放全部', (await page.textContent('#pbTitle')) === '夜航星');
  await page.click('#newPlBtn');
  await page.waitForTimeout(500);
  check('新建空歌单空状态', await page.locator('#plTracks .empty').count() === 1);
  await page.locator('.toast button', { hasText: '撤销' }).last().click();
  await page.waitForTimeout(300);
  check('撤销新建歌单', await page.locator('#sidePlaylists .pl-item').count() === 6);

  // 12. 全屏播放
  await page.click('[data-page="home"]');
  await page.waitForTimeout(300);
  await page.click('#pbExpand');
  await page.waitForTimeout(600);
  check('全屏播放打开', await page.locator('#fullplayer.on').count() === 1);
  check('全屏歌词渲染', await page.locator('#fpLyrics .lyr').count() > 5);
  await page.click('#fpNext');
  await page.waitForTimeout(300);
  check('全屏切歌同步胶囊', (await page.textContent('#fpTitle')) === (await page.textContent('#pbTitle')));
  await page.screenshot({ path: path.join(OUT, '21-fullplayer-live.png') });
  await page.keyboard.press('Escape');
  await page.waitForTimeout(300);
  check('Esc 关闭全屏', await page.locator('#fullplayer.on').count() === 0);

  // 13. 登录流程
  await page.click('#openAccount');
  await page.waitForTimeout(400);
  check('二维码绘制', await page.locator('#qrSvg rect').count() > 100);
  await page.click('#loginSubmit');
  await page.waitForTimeout(250);
  check('空表单报错', await page.locator('#fUser.bad').count() === 1);
  await page.fill('#lfUser', '13800138000');
  await page.fill('#lfPass', 'musea2026');
  await page.click('#loginSubmit');
  await page.waitForTimeout(1100);
  check('登录成功关闭弹窗', await page.locator('#accountModal.on').count() === 0);
  check('侧栏显示脱敏账号', (await page.textContent('#acctName')) === '138****8000', await page.textContent('#acctName'));
  check('问候语更新', (await page.textContent('#greetText')).includes('138****8000'));
  await page.click('#openAccount');
  await page.waitForTimeout(400);
  check('已登录显示资料页', await page.locator('#acctIn').isVisible());
  await page.click('#logoutBtn');
  await page.waitForTimeout(300);
  check('退出登录还原', (await page.textContent('#acctName')) === '未登录');

  // 14. 窗口 chrome
  await page.click('#btnMax');
  await page.waitForTimeout(400);
  check('最大化', await page.locator('#win.max').count() === 1);
  await page.click('#btnMax');
  await page.waitForTimeout(400);
  const w0 = (await page.locator('#win').boundingBox()).width;
  const se = await page.locator('.grip.se').boundingBox();
  await page.mouse.move(se.x + 3, se.y + 3);
  await page.mouse.down();
  await page.mouse.move(se.x - 160, se.y - 120, { steps: 12 });
  await page.mouse.up();
  await page.waitForTimeout(300);
  const w1 = (await page.locator('#win').boundingBox()).width;
  check('八边缩放改变宽度', w1 < w0 - 100, Math.round(w0) + ' -> ' + Math.round(w1));
  check('缩放后无横向溢出', await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1));
  await page.click('#btnMin');
  await page.waitForTimeout(500);
  check('最小化出现坞', await page.locator('#dock.on').count() === 1);
  await page.click('#dockRestore');
  await page.waitForTimeout(500);
  check('恢复窗口', await page.locator('#dock.on').count() === 0);
  await page.click('#openSettings'); await page.waitForTimeout(350);
  await page.click('[data-set="look"]'); await page.waitForTimeout(300);
  await page.click('#resetWin'); await page.waitForTimeout(400);
  await page.keyboard.press('Escape'); await page.waitForTimeout(300);
  check('重置尺寸回到默认', Math.abs((await page.locator('#win').boundingBox()).width - w0) < 3);

  // 15. 键盘快捷键
  await page.click('#view-home');
  await page.keyboard.press('q');
  await page.waitForTimeout(400);
  check('Q 打开队列', await page.locator('#sidepanel.open.queue').count() === 1);
  await page.keyboard.press('l');
  await page.waitForTimeout(400);
  check('L 切到歌词', await page.locator('#spLyrics').isVisible());
  await page.keyboard.press('Escape');
  await page.waitForTimeout(300);
  const volBefore = await page.inputValue('#pbVol');
  await page.keyboard.press('ArrowUp');
  await page.waitForTimeout(150);
  check('方向键调音量', Number(await page.inputValue('#pbVol')) === Number(volBefore) + 5);
  await page.keyboard.press('Control+k');
  await page.waitForTimeout(400);
  check('Cmd/Ctrl+K 聚焦搜索', await page.evaluate(() => document.activeElement.id) === 'bigSearch');

  // 16. 持久化
  await page.click('#openSettings'); await page.waitForTimeout(350);
  await page.click('[data-set="look"]'); await page.waitForTimeout(300);
  await page.click('[data-theme-set="ocean"]'); await page.waitForTimeout(300);
  await page.keyboard.press('Escape'); await page.waitForTimeout(250);
  const stored = await page.evaluate(() => JSON.parse(localStorage.getItem('musea-redesign') || '{}'));
  check('设置写入 localStorage', stored.theme === 'ocean', JSON.stringify({ theme: stored.theme, radius: stored.radius }));
  await page.reload();
  await page.waitForTimeout(600);
  check('刷新后主题保持', (await page.evaluate(() => document.body.dataset.theme)) === 'ocean');
  await page.evaluate(() => localStorage.removeItem('musea-redesign'));
  await page.reload();
  await page.waitForTimeout(500);

  // 17. 窄视口
  await page.setViewportSize({ width: 820, height: 900 });
  await page.waitForTimeout(500);
  check('窄视口无横向溢出', await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1));
  const pbBox = await page.locator('#playerbar').boundingBox();
  check('窄视口胶囊在窗口内', pbBox.x >= 0 && pbBox.x + pbBox.width <= 820);
  await page.click('#pbPlay'); await page.waitForTimeout(500);
  await page.click('#pbQueue'); await page.waitForTimeout(500);
  check('窄视口队列可打开', await page.locator('#sidepanel.open').count() === 1);
  await page.screenshot({ path: path.join(OUT, '22-narrow-queue.png') });
  await page.keyboard.press('Escape'); await page.waitForTimeout(300);
  await page.setViewportSize({ width: 1500, height: 950 });
  await page.waitForTimeout(400);

  // 18. 重复交互稳定性
  for (let i = 0; i < 12; i++) {
    await page.click('#pbPlay'); await page.waitForTimeout(60);
    await page.click('#pbNext'); await page.waitForTimeout(60);
  }
  await page.waitForTimeout(400);
  const timers = await page.evaluate(() => {
    let n = 0; const orig = window.setInterval;
    return { playing: document.body.classList.contains('paused') === false };
  });
  check('连续 24 次交互后仍在播放', timers.playing);
  const posA = await page.textContent('#pbCur');
  await page.waitForTimeout(1200);
  const posB = await page.textContent('#pbCur');
  check('计时器未重复叠加', posA !== posB && (parseInt(posB.split(':')[1]) - parseInt(posA.split(':')[1]) + 60) % 60 <= 2, posA + ' -> ' + posB);

  // 19. 最终截图
  await page.evaluate(() => { document.querySelectorAll('.toast').forEach(t => t.remove()); });
  await page.click('[data-page="home"]');
  await page.waitForTimeout(700);
  await page.screenshot({ path: path.join(OUT, '23-final-home.png') });

  check('无运行时错误', errors.length === 0, errors.slice(0, 6).join(' | '));

  await browser.close();
  const failed = results.filter(r => !r.ok);
  console.log('\n==== ' + (results.length - failed.length) + '/' + results.length + ' 通过 ====');
  if (failed.length) { console.log('失败项：'); failed.forEach(f => console.log(' - ' + f.name + ' :: ' + (f.detail || ''))); process.exitCode = 1; }
})().catch(e => { console.error('HARNESS ERROR', e); process.exitCode = 2; });