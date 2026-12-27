function churn(){let junk=[];for(let j=0;j<3000;j++)junk.push({a:j});return junk.length}
const a=[5,3,9,1];a.sort((x,y)=>{churn();return x-y});print(a.join());
const b=[5,3,9,1];b.sort((x,y)=>x-y);print(b.join());
const c=[5,3,9,1];c.sort((x,y)=>{let s=0;for(let i=0;i<100;i++)s+=i;return x-y});print(c.join());
const d=[{k:3},{k:1},{k:2}];d.sort((x,y)=>{churn();return x.k-y.k});print(JSON.stringify(d));
