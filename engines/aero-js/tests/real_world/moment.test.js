var m=globalThis.moment; console.log(m.utc('2020-02-29T12:00:00Z').add(1,'year').format('YYYY-MM-DD HH:mm dddd'), m.utc(0).fromNow(true).length>0, m.duration(90,'minutes').humanize());
