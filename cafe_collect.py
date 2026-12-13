# Вкладки сайта подгружаются асинхронно. Проверяем водоём каждой карточки,
# чтобы при переключении не сохранить предыдущий список под новым именем.
COLLECT = r"""
(async () => {
  const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
  if (!['https://rr4farmtrof.com', 'https://www.rr4farmtrof.com'].includes(location.origin)
      || location.pathname !== '/pages/cafe.php') return {error: 'Сначала откройте кафе ФармТрофа.'};
  const tabs = () => [...document.querySelectorAll('button.wb-item[data-wb]')];
  for (let i=0; i<20 && !tabs().length && !document.querySelector('.cafe-login-panel'); i++) await wait(500);
  const names = [...new Set(tabs().filter(b => Number(b.querySelector('.wb-count')?.textContent) > 0)
                                .map(b => b.dataset.wb))];
  if (document.querySelector('.cafe-login-panel') || !tabs().length)
    return {error: 'Войдите на ФармТроф и дождитесь появления заказов.'};
  if (!names.length) return {error: 'На странице пока нет доступных заказов.'};
  const original = tabs().find(b => b.classList.contains('active'))?.dataset.wb;
  const select = name => tabs().find(b => b.dataset.wb === name)?.click();
  const groups = [], missed = [];
  for (const name of names) {
    select(name);
    await wait(1800);
    let cards = [];
    for (let i=0; i<16; i++) {
      cards = [...document.querySelectorAll('#main .card[data-order-key]')];
      if (cards.length && cards.every(c => c.dataset.orderKey.split('|')[1] === name)) break;
      cards = [];
      await wait(500);
    }
    if (!cards.length) { missed.push(name); continue; }
    const orders = [];
    for (const c of cards) {
      const read = sel => c.querySelector(sel)?.textContent.trim() || '';
      const timer = read('.timer').match(/^(\d+):(\d\d)$/);
      if (!timer) {
        if (!c.classList.contains('order-expired') && !read('.timer').includes('Истёк')) missed.push(name);
        continue;
      }
      const units = Number(timer[1])*60 + Number(timer[2]);
      if (units && read('.fish-name')) orders.push({
        fish:read('.fish-name'), details:read('.card-meta'), price:read('.price-value'),
        expires:Date.now() + units * 2500
      });
    }
    if (!missed.includes(name)) groups.push({name, orders});
  }
  if (original) select(original);
  return {groups, missed:[...new Set(missed)]};
})()
"""
