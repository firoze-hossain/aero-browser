var H=globalThis.Handlebars; console.log(H.compile('{{#each xs}}<{{this}}>{{/each}} {{upper n}}')({xs:[1,2,3],n:'a'},{helpers:{upper:s=>s.toUpperCase()}}));
