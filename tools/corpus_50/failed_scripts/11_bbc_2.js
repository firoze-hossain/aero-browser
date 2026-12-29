// SITE: 11_bbc
// URL: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/0r8yqy9~18zbm.js
// ERROR: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/0r8yqy9~18zbm.js:1: SyntaxError (1:19): unterminated template expression
(globalThis.TURBOPACK||(globalThis.TURBOPACK=[])).push(["object"==typeof document?document.currentScript:void 0,81125,e=>{"use strict";let a={article:"content-types:dot",audio:"content-types:audio-new",brand:"content-types:audio-new",episode:"content-types:audio-new",link:"content-types:dot",live:"content-types:live",newsstream:"playback-avkx:stop",video:"playback-avkx:play"},t=["article","live","link"],s=Object.keys(a).filter(e=>!t.includes(e)).reduce((e,t)=>({...e,[t]:a[t]}),{});e.s(["ContentTypeIconMapper",0,a,"IndexCardLabelContentTypeIconMapper",0,s])},665624,e=>{"use strict";e.s(["isIncludedInArray",0,function(e,a){return a.includes(e)}],665624)},36254,74735,e=>{"use strict";var a=e.i(760814),t=e.i(665624),s=e.i(339228),i=e.i(222009);let l=["aberdeen","derby","ipswich","newport","st-albans","wrexham"],r=["dundee","edinburgh","lancaster","leeds","liverpool","milton","newcastle","northampton","southend"],p=["birmingham","glasgow","london","oxford","westminster","windsor"],n=["dundee","aberdeen"],o=["birmingham","edinburgh","glasgow","leeds","liverpool","london","oxford","westminster","westminster","windsor"];e.s(["iconWrapperId",0,"content-type-icon-wrapper","lDesktop",0,p,"labelId",0,"content-type-label","mDesktop",0,r,"mMobile",0,o,"sDesktop",0,l,"sMobile",0,n],74735);let d=["glasgow","birmingham","westminster"],c=a.default.div.withConfig({displayName:"IndexCardContentTypeLabel.styles__ContentTypeLabelStyled",componentId:"sc-a498a926-0"})`
  ${({$type:e,$hideOnMobile:l,$dark:r,theme:p})=>a.css`
    background-color: ${r?p.contentIndicator.large.onInverse.background.value:p.contentIndicator.large.normal.background.value};
    color: ${r?p.contentIndicator.large.onInverse.content.value:p.contentIndicator.large.normal.content.value};
    justify-content: center;
    justify-items: center;
    align-items: center;
    position: absolute;
    min-width: 24px;
    bottom: 0;
    display: grid;
    left: 0;
    ${(0,i.applyZIndex)("level2")};

    ${(0,s.applyStylesForBreakpoints)(a.css`
        left: ${(0,t.isIncludedInArray)(e,d)?"-16px":"0px"};
        display: ${l?"none":"grid"};
      `,"group2")}
  `}
`,y=a.default.div.withConfig({displayName:"IndexCardContentTypeLabel.styles__IconWrapper",componentId:"sc-a498a926-1"})`
  ${({$type:e})=>a.css`
    justify-content: center;
    align-items: center;
    display: flex;

    ${(0,t.isIncludedInArray)(e,l)&&a.css`
      height: 20px;
      width: 20px;
      margin: 2px;

      & > svg {
        height: 13px;
      }
    `}

    ${(0,t.isIncludedInArray)(e,r)&&a.css`
      height: 32px;
      width: 32px;
      margin: 4px;

      & > svg {
        height: 20px;
      }
    `}

    ${(0,t.isIncludedInArray)(e,p)&&a.css`
      height: 48px;
      width: 48px;
      margin: 8px;

      & > svg {
        height: 30px;
      }
    `}

    ${"southend"===e&&(0,s.applyStylesForBreakpoints)(a.css`
        height: 20px;
        width: 20px;
        margin: 4px;

        & > svg {
          height: 16px;
        }
      `,"group3")};

    ${(0,s.applyStylesForBreakpoints)(a.css`
        ${(0,t.isIncludedInArray)(e,n)&&a.css`
          height: 20px;
          width: 20px;
          margin: 2px;

          & > svg {
            height: 13px;
          }
        `}

        ${(0,t.isIncludedInArray)(e,o)&&a.css`
          height: 32px;
          width: 32px;
          margin: 4px;

          & > svg {
            height: 20px;
          }
        `}
      `,"group2")};
  `}
`;e.s(["ContentTypeLabelStyled",0,c,"IconWrapper",0,y],36254)},765919,752759,e=>{"use strict";e.s(["ContentTextMapper",0,{article:"",audio:"",link:"",live:"LIVE",video:""},"cardTypesWithIcon",0,["birmingham","cambridge","chester","dundee","edinburgh","glasgow","inverness","kingston","leeds","liverpool","london","londonderry","manchester","oxford","sheffield","windsor","westminster"],"cardTypesWithImages",0,["aberdeen","ashford","belfast","birmingham","brighton","derby","derry","dundee","edinburgh","glasgow","glastonbury","inverness","kingston","lancaster","leeds","liverpool","london","milton","newcastle","newport","northampton","oxford","sheffield","somerset","southend","st-albans","wakefield","windsor","westminster","wrexham"],"lDesktop",0,["london","windsor","oxford","glasgow","westminster"],"lMobile",0,["london","windsor","oxford","glasgow","westminster"],"mDesktop",0,["lancaster","liverpool","leeds","milton"],"mMobile",0,["lancaster","liverpool","leeds","milton"],"mediaContentTypes",0,["audio","video","brand","episode"],"sDesktop",0,["edinburgh","dundee","manchester","chester"],"sMobile",0,["edinburgh","dundee","manchester","chester"],"xlDesktop",0,["birmingham"],"xlMobile",0,["birmingham"],"xsDesktop",0,["cambridge","kingston"],"xsMobile",0,["cambridge","kingston"],"xxlDesktop",0,["sheffield"],"xxlMobile",0,["sheffield"]],765919),e.s(["cardsTypesWithFullWidth",0,["london","glasgow","oxford","birmingham","westminster","sheffield","windsor","nonPlayable"],"cardsWithExtraLargeTypo",0,["birmingham","sheffield"],"cardsWithExtraSmallTypo",0,["cambridge"],"cardsWithLargeTypo",0,["glasgow","london","oxford","westminster","windsor"],"cardsWithMediumTypo",0,["leeds","liverpool","newcastle","wrexham"],"cardsWithSmallTypo",0,["belfast","cardiff","chester","derby","derry","dundee","edinburgh","ipswich","manchester"],"londonGlasgow",0,["london","glasgow","westminster"]],752759)},803011,712787,e=>{"use strict";var a=e.i(391398),t=e.i(879677),s=e.i(665624),i=e.i(65739),l=e.i(81125),r=e.i(765919),p=e.i(760814),n=e.i(339228),o=e.i(570549),d=e.i(36254),c=e.i(752759);let y=p.default.div.withConfig({displayName:"IndexCardHeading.styles__TitleWrapperStyled",componentId:"sc-c7d910a6-0"})`
  ${({$type:e})=>p.css`
    width: 100%;
    margin-right: 0;

    ${"westminster"!==e&&p.css`
      ${(0,n.applyStylesForBreakpoints)(p.css`
          margin-right: 8px;
        `,"group2")};
    `}

    ${["birmingham","kingston"].includes(e)&&p.css`
      display: grid;
      row-gap: 8px;
      margin: 0;
      place-items: center;
    `}
  `}
`,g=p.default.div.withConfig({displayName:"IndexCardHeading.styles__TitleGravityWrapper",componentId:"sc-c7d910a6-1"})`
  ${({$cardType:e})=>p.css`
    ${!["liverpool","newcastle","kingston"].includes(e)&&p.css`
      ${(0,n.applyStylesForBreakpoints)(p.css`
          min-height: 32px;
          display: flex;
          align-items: center;
        `,"group2")};
      width: 100%;
    `}

    ${"birmingham"===e&&p.css`
      display: flex;
      justify-content: center;
      align-items: center;
      text-align: center;
      ${(0,n.applyStylesForBreakpoints)(p.css`
          min-height: 32px;
          display: flex;
        `,"group2")};
      width: 100%;
    `}

    ${"cambridge"===e&&p.css`
      &:hover {
        text-decoration: underline;
      }
    `}
  `}
`,h=e=>p.css`
  ${e?p.css`
        display: flex;
        flex-direction: row;
        justify-content: flex-start;
        float: none;
      `:p.css`
        float: left;
      `}
`,u=(0,p.default)(d.IconWrapper).withConfig({displayName:"IndexCardHeading.styles__InlineIconWrapper",componentId:"sc-c7d910a6-2"})`
  ${({$contentType:e,$type:a,theme:t,$isInverse:i,$firstTitleWordLength:l})=>p.css`
    color: ${t.text.default.value};
    grid-template-columns: auto auto;
    align-items: center;
    position: relative;
    padding-left: 2px;
    margin: 0 6px 0 0;
    display: grid;
    height: auto;
    width: auto;

    ${"westminster"===a?p.css`
          ${p.css`
  ${(0,n.applyStylesForBreakpoints)(p.css`
      ${h(l>30)};
    `,"group6")};

  ${(0,n.applyStylesForBreakpoints)(p.css`
      ${h(l>30)};
    `,"group5")};

  ${(0,n.applyStylesForBreakpoints)(p.css`
      ${h(l>30)};
    `,"group4")};

  ${(0,n.applyStylesForBreakpoints)(p.css`
      ${h(l>24)};
    `,"group3")};

  ${(0,n.applyStylesForBreakpoints)(p.css`
      ${h(l>16)};
    `,"group2")};
`}
        `:p.css`
          float: left;
        `}

    ${i&&p.css`
      color: ${t.text.onInverseBG.default.value};
    `}

    ${"live"===e&&p.css`
      color: ${t.live.default.value};
    `}


    ${(0,s.isIncludedInArray)(a,r.xsDesktop)&&p.css`
      gap: 1.6px;

      & > svg {
        height: 16.7px;
        width: 16.7px;
      }
    `}

    ${(0,s.isIncludedInArray)(a,r.sDesktop)&&p.css`
      gap: 1.8px;

      & > svg {
        height: 18.3px;
        width: 18.3px;
      }
    `}

    ${(0,s.isIncludedInArray)(a,r.mDesktop)&&p.css`
      gap: 2.3px;

      & > svg {
        height: 23px;
        width: 23px;
      }
    `}

    ${(0,s.isIncludedInArray)(a,r.lDesktop)&&p.css`
      gap: 2.6px;

      & > svg {
        height: 26.7px;
        width: 26.7px;
      }
    `}

    ${(0,s.isIncludedInArray)(a,r.xlDesktop)&&p.css`
      gap: 3px;

      & > svg {
        height: 30px;
        width: 30px;
      }
    `}

    ${(0,s.isIncludedInArray)(a,r.xxlDesktop)&&p.css`
      gap: 3.5px;

      & > svg {
        height: 35px;
        width: 35px;
      }
    `}

    ${(0,n.applyStylesForBreakpoints)(p.css`
        ${(0,s.isIncludedInArray)(a,r.xsMobile)&&p.css`
          gap: 1.6px;

          & > svg {
            height: 17px;
          }
        `}

        ${(0,s.isIncludedInArray)(a,r.sMobile)&&p.css`
          gap: 1.8px;

          & > svg {
            height: 18px;
          }
        `}

        ${(0,s.isIncludedInArray)(a,r.mMobile)&&p.css`
          gap: 2px;

          & > svg {
            height: 20px;
          }
        `}

        ${(0,s.isIncludedInArray)(a,r.lMobile)&&p.css`
          gap: 2.3px;

          & > svg {
            height: 23px;
          }
        `}

        ${(0,s.isIncludedInArray)(a,r.xlMobile)&&p.css`
          gap: 2.7px;

          & > svg {
            height: 27px;
          }
        `}

        ${(0,s.isIncludedInArray)(a,r.xxlMobile)&&p.css`
          gap: 3px;

          & > svg {
            height: 30px;
          }
        `}
      `,"group2")}
  `}
`,x=p.default.h2.withConfig({displayName:"IndexCardHeading.styles__CardHeadlineStyled",componentId:"sc-c7d910a6-3"})`
  ${({theme:e,$type:a,$isInverse:t})=>p.css`
    color: ${e.text.default.value};

    ${"leeds"===a&&p.css`
      margin-bottom: 4px;
      ${(0,n.applyStylesForBreakpoints)(p.css`
          margin-bottom: 0;
        `,"group2")};
    `}

    ${(0,s.isIncludedInArray)(a,c.cardsTypesWithFullWidth)&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.large.default.bpLarge)};
      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.large.default.bpSmall)};
        `,"group2")};
    `}

    ${t&&p.css`
      color: ${e.text.onInverseBG.default.value};
    `}

    ${(0,s.isIncludedInArray)(a,c.cardsWithExtraSmallTypo)&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpSmall)};
        `,"group2")};
    `}


    ${(0,s.isIncludedInArray)(a,c.cardsWithSmallTypo)&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.small.default.bpLarge)};
      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.small.default.bpSmall)};
        `,"group2")};
    `}


    ${(0,s.isIncludedInArray)(a,c.cardsWithMediumTypo)&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.medium.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.medium.default.bpSmall)};
        `,"group2")};
    `}

    ${(0,s.isIncludedInArray)(a,c.cardsWithLargeTypo)&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.large.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.large.default.bpSmall)};
        `,"group2")};
    `}


    ${(0,s.isIncludedInArray)(a,c.cardsWithExtraLargeTypo)&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.extraLargelight.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.extraLargelight.default.bpSmall)};
        `,"group2")};
    `}

    ${("liverpool"===a||"newcastle"===a)&&p.css`
      margin-bottom: 12px;
      ${(0,o.applyTypography)(e.promoHeadline.medium.default.bpLarge)};
      ${(0,n.applyStylesForBreakpoints)(p.css`
          margin-bottom: 8px;
          ${(0,o.applyTypography)(e.promoHeadline.small.default.bpSmall)};
        `,"group2")};
    `}

    ${"sheffield"===a&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.extraLarge.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.veryLarge.default.bpLarge)};
        `,"group4")};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.extraLarge.default.bpSmall)};
        `,"group2")};
    `}

    ${"kingston"===a&&p.css`
      text-align: center;
      max-width: 930px;
      ${(0,o.applyTypography)(e.maxMode.headline.extraLarge.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          max-width: 894px;
        `,"group5")}

      ${(0,n.applyStylesForBreakpoints)(p.css`
          max-width: unset;
        `,"group4")};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.maxMode.headline.large.default.bpLarge)};
        `,"group3")};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.maxMode.headline.extraLarge.default.bpSmall)};
        `,"group2")};
    `};

    ${"newport"===a&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.large.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.small.default.bpSmall)};
        `,"group2")};
    `};

    ${"st-albans"===a&&p.css`
      ${(0,o.applyTypography)(e.promoHeadline.small.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpLarge)};
        `,"group5")};

      ${(0,n.applyStylesForBreakpoints)(p.css`
          ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpSmall)};
        `,"group2")};
    `};

    ${"westminster"===a&&p.css`
      overflow-wrap: anywhere;
    `}
  `};
`,m=p.default.span.withConfig({displayName:"IndexCardHeading.styles__ContentTypeLabelStyled",componentId:"sc-c7d910a6-4"})`
  ${({theme:e,$isLive:a,$type:t,$isInverse:i})=>p.css`
    color: ${e.text.default.value};
    ${(0,s.isIncludedInArray)(t,r.xsDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlinexSmall.bpLarge)}
    ${(0,s.isIncludedInArray)(t,r.sDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineSmall.bpLarge)}
    ${(0,s.isIncludedInArray)(t,r.mDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineMedium.bpLarge)}
    ${(0,s.isIncludedInArray)(t,r.lDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineLarge.bpLarge)}
    ${(0,s.isIncludedInArray)(t,r.xlDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineVeryLarge.bpLarge)}
    ${(0,s.isIncludedInArray)(t,r.xxlDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineExtraLarge.bpLarge)}
    ${(0,n.applyStylesForBreakpoints)(p.css`
        ${(0,s.isIncludedInArray)(t,r.xsDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlinexSmall.bpSmall)}
        ${(0,s.isIncludedInArray)(t,r.sDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineSmall.bpSmall)}
        ${(0,s.isIncludedInArray)(t,r.mDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineMedium.bpSmall)}
        ${(0,s.isIncludedInArray)(t,r.lDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineLarge.bpSmall)}
        ${(0,s.isIncludedInArray)(t,r.xlDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineVeryLarge.bpSmall)}
        ${(0,s.isIncludedInArray)(t,r.xxlDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineExtraLarge.bpSmall)}
      `,"group2")};
    ${i&&p.css`
      color: ${e.text.onInverseBG.default.value};
    `}
    ${a&&p.css`
      color: ${e.live.default.value};
    `};
    text-decoration: none !important;
    text-transform: uppercase;
  `}
`,$=p.default.div.withConfig({displayName:"IndexCardHeading.styles__ExternalLinkIconStyled",componentId:"sc-c7d910a6-5"})`
  display: inline-flex;
  margin-left: 5px;
`;e.s(["CardHeadlineStyled",0,x,"ContentTypeLabelStyled",0,m,"ExternalLinkIconStyled",0,$,"InlineIconWrapper",0,u,"TitleGravityWrapper",0,g,"TitleWrapperStyled",0,y],712787),e.s(["default",0,({isInverse:e,contentType:p,type:n,title:o,isLiveNow:d,isLinkExternal:c=!1})=>{let h=d?"live":p,f=d&&(0,s.isIncludedInArray)(n,r.cardTypesWithIcon),I=r.mediaContentTypes.includes(h)&&!(0,s.isIncludedInArray)(n,r.cardTypesWithImages),b=l.ContentTypeIconMapper[h],[{length:v}]=(0,t.default)(o.split(" "),"");return(0,a.jsx)(g,{$cardType:n,children:(0,a.jsxs)(y,{$type:n,children:[(f||I)&&(0,a.jsxs)(u,{$isInverse:e,$contentType:h,$type:n,$firstTitleWordLength:v,children:[b&&(0,a.jsx)(i.default,{"data-testid":"inline-icon",name:b}),"video"!==p&&(0,a.jsx)(m,{$isLive:"live"===h,$isInverse:e,$type:n,children:r.ContentTextMapper[h]})]}),(0,a.jsxs)(x,{$isInverse:e,"data-testid":"card-headline",$type:n,children:[o,c&&(0,a.jsx)($,{children:(0,a.jsx)(i.default,{"data-testid":"external-link-icon",name:"actions:external-link",height:16,width:16})})]})]})})}],803011)},130388,e=>{"use strict";var a=e.i(391398),t=e.i(65739),s=e.i(81125),i=e.i(74735),l=e.i(36254);e.s(["default",0,({hideOnMobile:e,contentType:r,hideIcon:p,type:n,dark:o,height:d=30,width:c=30})=>{let y=s.IndexCardLabelContentTypeIconMapper[r];return y?(0,a.jsx)(l.ContentTypeLabelStyled,{$hideOnMobile:e,"data-testid":i.labelId,$type:n,$dark:o,children:!p&&(0,a.jsx)(l.IconWrapper,{"data-testid":i.iconWrapperId,$type:n,children:(0,a.jsx)(t.default,{type:y,name:y,height:d,width:c})})}):null}])},693858,e=>{"use strict";var a=e.i(391398),t=e.i(893409),s=e.i(65739),i=e.i(81125),l=e.i(765919),r=e.i(760814),p=e.i(665624),n=e.i(339228),o=e.i(570549),d=e.i(752759);let c=r.default.div.withConfig({displayName:"IndexCardLink.styles__IndexCardLinkStyled",componentId:"sc-bad2581e-0"})`
  display: flex;
  gap: 5px;
`,y=r.default.h4.withConfig({displayName:"IndexCardLink.styles__LinkHeadlineStyled",componentId:"sc-bad2581e-1"})`
  ${({theme:e,$type:a,$isInverse:t})=>r.css`
    ${(0,p.isIncludedInArray)(a,d.londonGlasgow)&&r.css`
      color: ${t?e.text.onInverseBG.default.value:e.text.default.value};

      &:hover {
        text-decoration: underline;
      }
      ${(0,n.applyStylesForBreakpoints)(r.css`
          ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpSmall)};
        `,"group2")}
      ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpLarge)};
    `};

    ${"kingston"===a&&r.css`
      &:hover {
        text-decoration: underline;
      }
    `}
  `}
`,g=r.default.div.withConfig({displayName:"IndexCardLink.styles__IconWrapperStyled",componentId:"sc-bad2581e-2"})`
  ${({theme:e,$contentType:a,$isInverse:t,$type:s})=>r.css`
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: 20px;
    height: 20px;

    ${t&&r.css`
      color: ${e.text.onInverseBG.default.value};
    `}

    ${"live"===a&&r.css`
      color: ${e.live.default.value};

      & > svg {
        height: 16px;
        width: 16px;
      }
    `}

    ${("article"===a||"link"===a)&&r.css`
      & > svg {
        scale: calc(2 / 3);
      }
    `}

    ${"video"===a&&r.css`
      & > svg {
        height: 12px;
        width: 12px;
      }
    `}


    ${"kingston"===s&&r.css`
      margin-top: 3px;

      ${(0,n.applyStylesForBreakpoints)(r.css`
          margin-top: 2px;
        `,"group2")};
    `}
  `}
`,h=r.default.span.withConfig({displayName:"IndexCardLink.styles__ContentTypeLabelStyled",componentId:"sc-bad2581e-3"})`
  ${({theme:e,$isLive:a,$isInverse:t})=>r.css`
    color: ${e.text.default.value};
    margin-right: 5px;
    ${(0,o.applyTypography)(e.kicker.indexcardHeadlinexSmall.bpLarge)}

    ${(0,n.applyStylesForBreakpoints)(r.css`
        ${(0,o.applyTypography)(e.kicker.indexcardHeadlinexSmall.bpSmall)}
      `,"group2")};

    ${t&&r.css`
      color: ${e.text.onInverseBG.default.value};
    `}

    ${a&&r.css`
      color: ${e.live.default.value};
    `};
  `}
`;e.s(["default",0,({url:e,headline:r,type:p="article",isLiveNow:n,cardType:o,isInverse:d})=>{let u="live"===p,x=u&&!n?"article":p,m=i.ContentTypeIconMapper[x],$=l.ContentTextMapper[p];return(0,a.jsx)(t.default,{analyticsProps:{item_name:`IndexCardLink - ${o}`},href:e,children:(0,a.jsxs)(c,{children:[m&&(0,a.jsx)(g,{$contentType:x,$isInverse:d,$type:o,children:(0,a.jsx)(s.default,{"data-testid":"inline-icon",name:m})}),(0,a.jsxs)(y,{"data-testid":"card-related-headline",$isInverse:d,$type:o,children:[!!$&&(!u||n)&&(0,a.jsx)(h,{$isLive:u,$isInverse:d,children:$}),r]})]})})}],693858)},674175,e=>{"use strict";var a=e.i(391398),t=e.i(693858),s=e.i(760814),i=e.i(339228),l=e.i(570549);let r=s.default.div.withConfig({displayName:"IndexCardLinks.styles__LinkWrapperStyled",componentId:"sc-2ebd23b4-0"})`
  ${({$type:e,$layout:a,$columns:t,theme:r,$isInverse:p})=>s.css`
    display: grid;
    ${("london"===e||"westminster"===e)&&"separate"===a&&s.css`
      background-color: ${p?r.container.onInverseBG2.value:"transparent"};
      grid-template-columns: repeat(${t}, 1fr);
      justify-items: center;
      align-items: center;
      display: none;

      ${1===t&&s.css`
        justify-items: start;
      `}

      & > * {
        border-right: 1px solid
          ${p?r.divider.onInverseBG.lowEmphasis.value:r.divider.lowEmphasis.value};
        padding-right: 8px;
        padding-left: 16px;
      }

      & :last-child {
        border-right: none;
      }

      & :first-child {
        padding-left: 0;
      }

      ${(0,i.applyStylesForBreakpoints)(s.css`
          display: grid;
        `,"group4")}

      ${(0,i.applyStylesForBreakpoints)(s.css`
          display: none;
        `,"group2")}
    `}

    ${"london"===e&&"withText"===a&&s.css`
      & > * {
        border-top: 1px solid
          ${p?r.divider.onInverseBG.lowEmphasis.value:r.divider.lowEmphasis.value};
        padding-bottom: 12px;
        padding-right: 8px;
        padding-top: 12px;
      }
    `}


    ${"westminster"===e&&s.css`
      align-items: center;
      display: grid;
      gap: 16px;
    `}


    ${"london"===e&&"withText"===a&&s.css`
      align-items: center;

      & > * {
        padding-bottom: 12px;
        padding-right: 8px;
        padding-top: 12px;
      }

      ${(0,i.applyStylesForBreakpoints)(s.css`
          display: none;
        `,"group3","group4")}

      ${(0,i.applyStylesForBreakpoints)(s.css`
          display: grid;
        `,"group2")}
    `}

    ${"glasgow"===e&&"separate"===a&&s.css`
      padding-bottom: 16px;
      border-bottom: 2px solid ${r.divider.mediumEmphasis.value};
      grid-template-columns: repeat(${t}, 1fr);
      justify-items: center;
      align-items: center;

      & > * {
        border-right: 1px solid ${r.divider.lowEmphasis.value};
        padding-right: 8px;
        padding-left: 16px;
      }

      & :last-child {
        border-right: none;
        padding-bottom: 0;
      }

      & :first-child {
        padding-left: 0;
        padding-top: 0;
      }

      ${(0,i.applyStylesForBreakpoints)(s.css`
          & > * {
            border-right: none;
            border-bottom: 1px solid ${r.divider.lowEmphasis.value};
            padding-bottom: 12px;
            padding-right: 8px;
            padding-top: 12px;
            padding-left: 0;
          }

          & > div:last-of-type {
            border-bottom: none;
          }

          grid-template-columns: 1fr;
          justify-items: stretch;
          display: grid;
        `,"group3")}
    `}

    ${"glasgow"===e&&"withText"===a&&s.css`
      display: none;
    `}

    ${"kingston"===e&&s.css`
      row-gap: 16px;

      > * {
        padding-bottom: 24px;
        ${(0,l.applyTypography)(r.maxMode.contextLinks.default.bpLarge)}

        &:not(:last-child) {
          border-bottom: 1px solid ${r.divider.lowEmphasis.value};
        }

        ${(0,i.applyStylesForBreakpoints)(s.css`
            ${(0,l.applyTypography)(r.maxMode.contextLinks.default.bpSmall)}
          `,"group2")}
      }
    `}
  `};
`;e.s(["default",0,({relatedUrls:e,layout:s,cardType:i,isInverse:l})=>(0,a.jsx)(r,{"data-testid":"card-relatedUrls",$columns:e?.length,$isInverse:l,$layout:s,$type:i,children:e.map((e,s)=>(0,a.jsx)(t.default,{...e,isInverse:l,cardType:i},s))})],674175)},64506,e=>{"use strict";var a=e.i(391398),t=e.i(893409),s=e.i(179286),i=e.i(130388),l=e.i(803011),r=e.i(674175),p=e.i(65739),n=e.i(760814),o=e.i(339228),d=e.i(570549);let c=n.default.a.withConfig({displayName:"SeeMoreCta.styles__SeeMoreAnchorStyled",componentId:"sc-acfe53cf-0"})`
  ${({theme:e})=>n.css`
    display: flex;
    flex-direction: row;
    column-gap: 4px;
    height: 44px;
    align-items: center;
    ${(0,d.applyTypography)(e.textLink.large.regular.bpLarge)};
    text-decoration: none;
    cursor: pointer;
    color: unset;

    &:hover {
      text-decoration: underline;
    }

    ${(0,o.applyStylesForBreakpoints)(n.css`
        justify-content: center;
      `,"group4")}
  `}
`,y=({href:e,children:s})=>e?(0,a.jsx)(t.default,{href:e,styledAnchor:c,children:s}):null,g=({url:e,label:t})=>(0,a.jsxs)(y,{href:e,children:[(0,a.jsx)("p",{children:t??"More on this story"}),(0,a.jsx)(p.default,{name:"arrows:chevron-right"})]});var h=e.i(222009),u=e.i(712787);let x=n.default.div.withConfig({displayName:"Kingston.styles__KingstonStyled",componentId:"sc-8d9e4e1f-0"})`
  ${({$hasRelatedUrls:e})=>n.css`
    display: grid;
    position: relative;
    row-gap: 32px;
    column-gap: 24px;
    padding-block: 24px 16px;
    padding-inline: 16px;

    &:hover {
      ${$} img {
        opacity: 0.8;
      }

      ${u.TitleGravityWrapper} {
        text-decoration: underline;
      }
    }

    a:not(${f} a)::before {
      content: '';
      position: absolute;
      inset: 0;
      ${(0,h.applyZIndex)("level0")};
    }

    ${f} a {
      position: relative;
      ${(0,h.applyZIndex)("level1")};

      &::before {
        content: none;
      }
    }

    ${e?n.css`
          grid-template-areas: 'title title' 'image related-urls';
        `:n.css`
          grid-template-areas: 'title' 'image';
        `};

    ${(0,o.applyStylesForBreakpoints)(n.css`
        grid-template-areas: 'title' ' image';
        padding-inline: 78px;
        padding-block: 24px 0;

        ${e&&n.css`
          grid-template-areas: 'title' 'image' 'related-urls';
        `}
      `,"group4")};

    ${(0,o.applyStylesForBreakpoints)(n.css`
        padding-inline: 40px;
      `,"group3")};

    ${(0,o.applyStylesForBreakpoints)(n.css`
        row-gap: 24px;
        padding-inline: 32px;
      `,"group2")};
  `};
`,m=n.default.div.withConfig({displayName:"Kingston.styles__KingstonTitleAreaStyled",componentId:"sc-8d9e4e1f-1"})`
  grid-area: title;
`,$=n.default.div.withConfig({displayName:"Kingston.styles__KingstonImageAreaStyled",componentId:"sc-8d9e4e1f-2"})`
  ${({$hasRelatedUrls:e})=>n.css`
    position: relative;
    grid-area: image;
    aspect-ratio: 16 / 9;
    overflow: hidden;

    ${e?n.css`
          width: clamp(604px, 55vw, 722px);
          justify-self: right;
          align-self: start;
        `:n.css`
          width: clamp(894px, 75vw, 932px);
          justify-self: center;
        `}

    ${(0,o.applyStylesForBreakpoints)(n.css`
        width: unset;
        justify-self: unset;
      `,"group4")};

    img {
      width: 100%;
      height: 100%;
      object-fit: cover;
      display: block;
    }
  `};
`,f=n.default.div.withConfig({displayName:"Kingston.styles__KingstonRelatedUrlsAreaStyled",componentId:"sc-8d9e4e1f-3"})`
  grid-area: related-urls;
  justify-self: left;
  width: 290px;
  ${(0,h.applyZIndex)("level1")};

  ${(0,o.applyStylesForBreakpoints)(n.css`
      width: 307px;
    `,"group5")};

  ${(0,o.applyStylesForBreakpoints)(n.css`
      width: 100%;
      ${c} {
        width: fit-content;
        margin: auto;
      }
    `,"group4")};
`;e.s(["default",0,({isLiveNow:e,title:p,metadata:n,image:o,relatedUrls:d=[],href:c,cta:y,linkType:h})=>{let{contentType:u="article"}=n,I=!!d.length;return(0,a.jsxs)(x,{$hasRelatedUrls:I,"data-testid":`kingston-${u}`,children:[(0,a.jsx)(m,{children:(0,a.jsx)(t.default,{href:c,linkType:h,children:p&&(0,a.jsx)(l.default,{title:p,isLiveNow:e,contentType:u,type:"kingston"})})}),o&&(0,a.jsxs)($,{$hasRelatedUrls:I,children:[(0,a.jsx)(s.default,{...o,isFullHeight:!0,cardType:"kingston",isInverse:!1,testId:"kingston-image"}),(0,a.jsx)(i.default,{contentType:u,type:"kingston"})]}),I&&(0,a.jsxs)(f,{children:[(0,a.jsx)(r.default,{relatedUrls:d,layout:"withText",cardType:"kingston"}),(0,a.jsx)(g,{...y})]})]})}],64506)},593624,e=>{e.n(e.i(64506))}]);