// SITE: 11_bbc
// URL: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/0ytibk9~7yifn.js
// ERROR: https://static.files.bbci.co.uk/bbcdotcom/web/20261214-134836-85fa41079a-web-3.33.0-1/_next/static/chunks/0ytibk9~7yifn.js:1: SyntaxError (1:19): unterminated template expression
(globalThis.TURBOPACK||(globalThis.TURBOPACK=[])).push(["object"==typeof document?document.currentScript:void 0,81125,e=>{"use strict";let a={article:"content-types:dot",audio:"content-types:audio-new",brand:"content-types:audio-new",episode:"content-types:audio-new",link:"content-types:dot",live:"content-types:live",newsstream:"playback-avkx:stop",video:"playback-avkx:play"},r=["article","live","link"],t=Object.keys(a).filter(e=>!r.includes(e)).reduce((e,r)=>({...e,[r]:a[r]}),{});e.s(["ContentTypeIconMapper",0,a,"IndexCardLabelContentTypeIconMapper",0,t])},665624,e=>{"use strict";e.s(["isIncludedInArray",0,function(e,a){return a.includes(e)}],665624)},36254,74735,e=>{"use strict";var a=e.i(760814),r=e.i(665624),t=e.i(339228),s=e.i(222009);let l=["aberdeen","derby","ipswich","newport","st-albans","wrexham"],p=["dundee","edinburgh","lancaster","leeds","liverpool","milton","newcastle","northampton","southend"],i=["birmingham","glasgow","london","oxford","westminster","windsor"],n=["dundee","aberdeen"],o=["birmingham","edinburgh","glasgow","leeds","liverpool","london","oxford","westminster","westminster","windsor"];e.s(["iconWrapperId",0,"content-type-icon-wrapper","lDesktop",0,i,"labelId",0,"content-type-label","mDesktop",0,p,"mMobile",0,o,"sDesktop",0,l,"sMobile",0,n],74735);let d=["glasgow","birmingham","westminster"],c=a.default.div.withConfig({displayName:"IndexCardContentTypeLabel.styles__ContentTypeLabelStyled",componentId:"sc-a498a926-0"})`
  ${({$type:e,$hideOnMobile:l,$dark:p,theme:i})=>a.css`
    background-color: ${p?i.contentIndicator.large.onInverse.background.value:i.contentIndicator.large.normal.background.value};
    color: ${p?i.contentIndicator.large.onInverse.content.value:i.contentIndicator.large.normal.content.value};
    justify-content: center;
    justify-items: center;
    align-items: center;
    position: absolute;
    min-width: 24px;
    bottom: 0;
    display: grid;
    left: 0;
    ${(0,s.applyZIndex)("level2")};

    ${(0,t.applyStylesForBreakpoints)(a.css`
        left: ${(0,r.isIncludedInArray)(e,d)?"-16px":"0px"};
        display: ${l?"none":"grid"};
      `,"group2")}
  `}
`,y=a.default.div.withConfig({displayName:"IndexCardContentTypeLabel.styles__IconWrapper",componentId:"sc-a498a926-1"})`
  ${({$type:e})=>a.css`
    justify-content: center;
    align-items: center;
    display: flex;

    ${(0,r.isIncludedInArray)(e,l)&&a.css`
      height: 20px;
      width: 20px;
      margin: 2px;

      & > svg {
        height: 13px;
      }
    `}

    ${(0,r.isIncludedInArray)(e,p)&&a.css`
      height: 32px;
      width: 32px;
      margin: 4px;

      & > svg {
        height: 20px;
      }
    `}

    ${(0,r.isIncludedInArray)(e,i)&&a.css`
      height: 48px;
      width: 48px;
      margin: 8px;

      & > svg {
        height: 30px;
      }
    `}

    ${"southend"===e&&(0,t.applyStylesForBreakpoints)(a.css`
        height: 20px;
        width: 20px;
        margin: 4px;

        & > svg {
          height: 16px;
        }
      `,"group3")};

    ${(0,t.applyStylesForBreakpoints)(a.css`
        ${(0,r.isIncludedInArray)(e,n)&&a.css`
          height: 20px;
          width: 20px;
          margin: 2px;

          & > svg {
            height: 13px;
          }
        `}

        ${(0,r.isIncludedInArray)(e,o)&&a.css`
          height: 32px;
          width: 32px;
          margin: 4px;

          & > svg {
            height: 20px;
          }
        `}
      `,"group2")};
  `}
`;e.s(["ContentTypeLabelStyled",0,c,"IconWrapper",0,y],36254)},765919,752759,e=>{"use strict";e.s(["ContentTextMapper",0,{article:"",audio:"",link:"",live:"LIVE",video:""},"cardTypesWithIcon",0,["birmingham","cambridge","chester","dundee","edinburgh","glasgow","inverness","kingston","leeds","liverpool","london","londonderry","manchester","oxford","sheffield","windsor","westminster"],"cardTypesWithImages",0,["aberdeen","ashford","belfast","birmingham","brighton","derby","derry","dundee","edinburgh","glasgow","glastonbury","inverness","kingston","lancaster","leeds","liverpool","london","milton","newcastle","newport","northampton","oxford","sheffield","somerset","southend","st-albans","wakefield","windsor","westminster","wrexham"],"lDesktop",0,["london","windsor","oxford","glasgow","westminster"],"lMobile",0,["london","windsor","oxford","glasgow","westminster"],"mDesktop",0,["lancaster","liverpool","leeds","milton"],"mMobile",0,["lancaster","liverpool","leeds","milton"],"mediaContentTypes",0,["audio","video","brand","episode"],"sDesktop",0,["edinburgh","dundee","manchester","chester"],"sMobile",0,["edinburgh","dundee","manchester","chester"],"xlDesktop",0,["birmingham"],"xlMobile",0,["birmingham"],"xsDesktop",0,["cambridge","kingston"],"xsMobile",0,["cambridge","kingston"],"xxlDesktop",0,["sheffield"],"xxlMobile",0,["sheffield"]],765919),e.s(["cardsTypesWithFullWidth",0,["london","glasgow","oxford","birmingham","westminster","sheffield","windsor","nonPlayable"],"cardsWithExtraLargeTypo",0,["birmingham","sheffield"],"cardsWithExtraSmallTypo",0,["cambridge"],"cardsWithLargeTypo",0,["glasgow","london","oxford","westminster","windsor"],"cardsWithMediumTypo",0,["leeds","liverpool","newcastle","wrexham"],"cardsWithSmallTypo",0,["belfast","cardiff","chester","derby","derry","dundee","edinburgh","ipswich","manchester"],"londonGlasgow",0,["london","glasgow","westminster"]],752759)},803011,712787,e=>{"use strict";var a=e.i(391398),r=e.i(879677),t=e.i(665624),s=e.i(65739),l=e.i(81125),p=e.i(765919),i=e.i(760814),n=e.i(339228),o=e.i(570549),d=e.i(36254),c=e.i(752759);let y=i.default.div.withConfig({displayName:"IndexCardHeading.styles__TitleWrapperStyled",componentId:"sc-c7d910a6-0"})`
  ${({$type:e})=>i.css`
    width: 100%;
    margin-right: 0;

    ${"westminster"!==e&&i.css`
      ${(0,n.applyStylesForBreakpoints)(i.css`
          margin-right: 8px;
        `,"group2")};
    `}

    ${["birmingham","kingston"].includes(e)&&i.css`
      display: grid;
      row-gap: 8px;
      margin: 0;
      place-items: center;
    `}
  `}
`,g=i.default.div.withConfig({displayName:"IndexCardHeading.styles__TitleGravityWrapper",componentId:"sc-c7d910a6-1"})`
  ${({$cardType:e})=>i.css`
    ${!["liverpool","newcastle","kingston"].includes(e)&&i.css`
      ${(0,n.applyStylesForBreakpoints)(i.css`
          min-height: 32px;
          display: flex;
          align-items: center;
        `,"group2")};
      width: 100%;
    `}

    ${"birmingham"===e&&i.css`
      display: flex;
      justify-content: center;
      align-items: center;
      text-align: center;
      ${(0,n.applyStylesForBreakpoints)(i.css`
          min-height: 32px;
          display: flex;
        `,"group2")};
      width: 100%;
    `}

    ${"cambridge"===e&&i.css`
      &:hover {
        text-decoration: underline;
      }
    `}
  `}
`,h=e=>i.css`
  ${e?i.css`
        display: flex;
        flex-direction: row;
        justify-content: flex-start;
        float: none;
      `:i.css`
        float: left;
      `}
`,m=(0,i.default)(d.IconWrapper).withConfig({displayName:"IndexCardHeading.styles__InlineIconWrapper",componentId:"sc-c7d910a6-2"})`
  ${({$contentType:e,$type:a,theme:r,$isInverse:s,$firstTitleWordLength:l})=>i.css`
    color: ${r.text.default.value};
    grid-template-columns: auto auto;
    align-items: center;
    position: relative;
    padding-left: 2px;
    margin: 0 6px 0 0;
    display: grid;
    height: auto;
    width: auto;

    ${"westminster"===a?i.css`
          ${i.css`
  ${(0,n.applyStylesForBreakpoints)(i.css`
      ${h(l>30)};
    `,"group6")};

  ${(0,n.applyStylesForBreakpoints)(i.css`
      ${h(l>30)};
    `,"group5")};

  ${(0,n.applyStylesForBreakpoints)(i.css`
      ${h(l>30)};
    `,"group4")};

  ${(0,n.applyStylesForBreakpoints)(i.css`
      ${h(l>24)};
    `,"group3")};

  ${(0,n.applyStylesForBreakpoints)(i.css`
      ${h(l>16)};
    `,"group2")};
`}
        `:i.css`
          float: left;
        `}

    ${s&&i.css`
      color: ${r.text.onInverseBG.default.value};
    `}

    ${"live"===e&&i.css`
      color: ${r.live.default.value};
    `}


    ${(0,t.isIncludedInArray)(a,p.xsDesktop)&&i.css`
      gap: 1.6px;

      & > svg {
        height: 16.7px;
        width: 16.7px;
      }
    `}

    ${(0,t.isIncludedInArray)(a,p.sDesktop)&&i.css`
      gap: 1.8px;

      & > svg {
        height: 18.3px;
        width: 18.3px;
      }
    `}

    ${(0,t.isIncludedInArray)(a,p.mDesktop)&&i.css`
      gap: 2.3px;

      & > svg {
        height: 23px;
        width: 23px;
      }
    `}

    ${(0,t.isIncludedInArray)(a,p.lDesktop)&&i.css`
      gap: 2.6px;

      & > svg {
        height: 26.7px;
        width: 26.7px;
      }
    `}

    ${(0,t.isIncludedInArray)(a,p.xlDesktop)&&i.css`
      gap: 3px;

      & > svg {
        height: 30px;
        width: 30px;
      }
    `}

    ${(0,t.isIncludedInArray)(a,p.xxlDesktop)&&i.css`
      gap: 3.5px;

      & > svg {
        height: 35px;
        width: 35px;
      }
    `}

    ${(0,n.applyStylesForBreakpoints)(i.css`
        ${(0,t.isIncludedInArray)(a,p.xsMobile)&&i.css`
          gap: 1.6px;

          & > svg {
            height: 17px;
          }
        `}

        ${(0,t.isIncludedInArray)(a,p.sMobile)&&i.css`
          gap: 1.8px;

          & > svg {
            height: 18px;
          }
        `}

        ${(0,t.isIncludedInArray)(a,p.mMobile)&&i.css`
          gap: 2px;

          & > svg {
            height: 20px;
          }
        `}

        ${(0,t.isIncludedInArray)(a,p.lMobile)&&i.css`
          gap: 2.3px;

          & > svg {
            height: 23px;
          }
        `}

        ${(0,t.isIncludedInArray)(a,p.xlMobile)&&i.css`
          gap: 2.7px;

          & > svg {
            height: 27px;
          }
        `}

        ${(0,t.isIncludedInArray)(a,p.xxlMobile)&&i.css`
          gap: 3px;

          & > svg {
            height: 30px;
          }
        `}
      `,"group2")}
  `}
`,u=i.default.h2.withConfig({displayName:"IndexCardHeading.styles__CardHeadlineStyled",componentId:"sc-c7d910a6-3"})`
  ${({theme:e,$type:a,$isInverse:r})=>i.css`
    color: ${e.text.default.value};

    ${"leeds"===a&&i.css`
      margin-bottom: 4px;
      ${(0,n.applyStylesForBreakpoints)(i.css`
          margin-bottom: 0;
        `,"group2")};
    `}

    ${(0,t.isIncludedInArray)(a,c.cardsTypesWithFullWidth)&&i.css`
      ${(0,o.applyTypography)(e.promoHeadline.large.default.bpLarge)};
      ${(0,n.applyStylesForBreakpoints)(i.css`
          ${(0,o.applyTypography)(e.promoHeadline.large.default.bpSmall)};
        `,"group2")};
    `}

    ${r&&i.css`
      color: ${e.text.onInverseBG.default.value};
    `}

    ${(0,t.isIncludedInArray)(a,c.cardsWithExtraSmallTypo)&&i.css`
      ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(i.css`
          ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpSmall)};
        `,"group2")};
    `}


    ${(0,t.isIncludedInArray)(a,c.cardsWithSmallTypo)&&i.css`
      ${(0,o.applyTypography)(e.promoHeadline.small.default.bpLarge)};
      ${(0,n.applyStylesForBreakpoints)(i.css`
          ${(0,o.applyTypography)(e.promoHeadline.small.default.bpSmall)};
        `,"group2")};
    `}


    ${(0,t.isIncludedInArray)(a,c.cardsWithMediumTypo)&&i.css`
      ${(0,o.applyTypography)(e.promoHeadline.medium.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(i.css`
          ${(0,o.applyTypography)(e.promoHeadline.medium.default.bpSmall)};
        `,"group2")};
    `}

    ${(0,t.isIncludedInArray)(a,c.cardsWithLargeTypo)&&i.css`
      ${(0,o.applyTypography)(e.promoHeadline.large.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(i.css`
          ${(0,o.applyTypography)(e.promoHeadline.large.default.bpSmall)};
        `,"group2")};
    `}


    ${(0,t.isIncludedInArray)(a,c.cardsWithExtraLargeTypo)&&i.css`
      ${(0,o.applyTypography)(e.promoHeadline.extraLargelight.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(i.css`
          ${(0,o.applyTypography)(e.promoHeadline.extraLargelight.default.bpSmall)};
        `,"group2")};
    `}

    ${("liverpool"===a||"newcastle"===a)&&i.css`
      margin-bottom: 12px;
      ${(0,o.applyTypography)(e.promoHeadline.medium.default.bpLarge)};
      ${(0,n.applyStylesForBreakpoints)(i.css`
          margin-bottom: 8px;
          ${(0,o.applyTypography)(e.promoHeadline.small.default.bpSmall)};
        `,"group2")};
    `}

    ${"sheffield"===a&&i.css`
      ${(0,o.applyTypography)(e.promoHeadline.extraLarge.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(i.css`
          ${(0,o.applyTypography)(e.promoHeadline.veryLarge.default.bpLarge)};
        `,"group4")};

      ${(0,n.applyStylesForBreakpoints)(i.css`
          ${(0,o.applyTypography)(e.promoHeadline.extraLarge.default.bpSmall)};
        `,"group2")};
    `}

    ${"kingston"===a&&i.css`
      text-align: center;
      max-width: 930px;
      ${(0,o.applyTypography)(e.maxMode.headline.extraLarge.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(i.css`
          max-width: 894px;
        `,"group5")}

      ${(0,n.applyStylesForBreakpoints)(i.css`
          max-width: unset;
        `,"group4")};

      ${(0,n.applyStylesForBreakpoints)(i.css`
          ${(0,o.applyTypography)(e.maxMode.headline.large.default.bpLarge)};
        `,"group3")};

      ${(0,n.applyStylesForBreakpoints)(i.css`
          ${(0,o.applyTypography)(e.maxMode.headline.extraLarge.default.bpSmall)};
        `,"group2")};
    `};

    ${"newport"===a&&i.css`
      ${(0,o.applyTypography)(e.promoHeadline.large.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(i.css`
          ${(0,o.applyTypography)(e.promoHeadline.small.default.bpSmall)};
        `,"group2")};
    `};

    ${"st-albans"===a&&i.css`
      ${(0,o.applyTypography)(e.promoHeadline.small.default.bpLarge)};

      ${(0,n.applyStylesForBreakpoints)(i.css`
          ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpLarge)};
        `,"group5")};

      ${(0,n.applyStylesForBreakpoints)(i.css`
          ${(0,o.applyTypography)(e.promoHeadline.xSmall.default.bpSmall)};
        `,"group2")};
    `};

    ${"westminster"===a&&i.css`
      overflow-wrap: anywhere;
    `}
  `};
`,x=i.default.span.withConfig({displayName:"IndexCardHeading.styles__ContentTypeLabelStyled",componentId:"sc-c7d910a6-4"})`
  ${({theme:e,$isLive:a,$type:r,$isInverse:s})=>i.css`
    color: ${e.text.default.value};
    ${(0,t.isIncludedInArray)(r,p.xsDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlinexSmall.bpLarge)}
    ${(0,t.isIncludedInArray)(r,p.sDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineSmall.bpLarge)}
    ${(0,t.isIncludedInArray)(r,p.mDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineMedium.bpLarge)}
    ${(0,t.isIncludedInArray)(r,p.lDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineLarge.bpLarge)}
    ${(0,t.isIncludedInArray)(r,p.xlDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineVeryLarge.bpLarge)}
    ${(0,t.isIncludedInArray)(r,p.xxlDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineExtraLarge.bpLarge)}
    ${(0,n.applyStylesForBreakpoints)(i.css`
        ${(0,t.isIncludedInArray)(r,p.xsDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlinexSmall.bpSmall)}
        ${(0,t.isIncludedInArray)(r,p.sDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineSmall.bpSmall)}
        ${(0,t.isIncludedInArray)(r,p.mDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineMedium.bpSmall)}
        ${(0,t.isIncludedInArray)(r,p.lDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineLarge.bpSmall)}
        ${(0,t.isIncludedInArray)(r,p.xlDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineVeryLarge.bpSmall)}
        ${(0,t.isIncludedInArray)(r,p.xxlDesktop)&&(0,o.applyTypography)(e.kicker.indexcardHeadlineExtraLarge.bpSmall)}
      `,"group2")};
    ${s&&i.css`
      color: ${e.text.onInverseBG.default.value};
    `}
    ${a&&i.css`
      color: ${e.live.default.value};
    `};
    text-decoration: none !important;
    text-transform: uppercase;
  `}
`,$=i.default.div.withConfig({displayName:"IndexCardHeading.styles__ExternalLinkIconStyled",componentId:"sc-c7d910a6-5"})`
  display: inline-flex;
  margin-left: 5px;
`;e.s(["CardHeadlineStyled",0,u,"ContentTypeLabelStyled",0,x,"ExternalLinkIconStyled",0,$,"InlineIconWrapper",0,m,"TitleGravityWrapper",0,g,"TitleWrapperStyled",0,y],712787),e.s(["default",0,({isInverse:e,contentType:i,type:n,title:o,isLiveNow:d,isLinkExternal:c=!1})=>{let h=d?"live":i,I=d&&(0,t.isIncludedInArray)(n,p.cardTypesWithIcon),f=p.mediaContentTypes.includes(h)&&!(0,t.isIncludedInArray)(n,p.cardTypesWithImages),b=l.ContentTypeIconMapper[h],[{length:k}]=(0,r.default)(o.split(" "),"");return(0,a.jsx)(g,{$cardType:n,children:(0,a.jsxs)(y,{$type:n,children:[(I||f)&&(0,a.jsxs)(m,{$isInverse:e,$contentType:h,$type:n,$firstTitleWordLength:k,children:[b&&(0,a.jsx)(s.default,{"data-testid":"inline-icon",name:b}),"video"!==i&&(0,a.jsx)(x,{$isLive:"live"===h,$isInverse:e,$type:n,children:p.ContentTextMapper[h]})]}),(0,a.jsxs)(u,{$isInverse:e,"data-testid":"card-headline",$type:n,children:[o,c&&(0,a.jsx)($,{children:(0,a.jsx)(s.default,{"data-testid":"external-link-icon",name:"actions:external-link",height:16,width:16})})]})]})})}],803011)},130388,e=>{"use strict";var a=e.i(391398),r=e.i(65739),t=e.i(81125),s=e.i(74735),l=e.i(36254);e.s(["default",0,({hideOnMobile:e,contentType:p,hideIcon:i,type:n,dark:o,height:d=30,width:c=30})=>{let y=t.IndexCardLabelContentTypeIconMapper[p];return y?(0,a.jsx)(l.ContentTypeLabelStyled,{$hideOnMobile:e,"data-testid":s.labelId,$type:n,$dark:o,children:!i&&(0,a.jsx)(l.IconWrapper,{"data-testid":s.iconWrapperId,$type:n,children:(0,a.jsx)(r.default,{type:y,name:y,height:d,width:c})})}):null}])},333789,e=>{"use strict";var a=e.i(391398),r=e.i(893409),t=e.i(179286),s=e.i(130388),l=e.i(803011),p=e.i(760814),i=e.i(339228),n=e.i(570549);let o=p.default.p.withConfig({displayName:"Birmingham.styles__DescriptionStyled",componentId:"sc-6a97699-0"})`
  ${({theme:e})=>p.css`
    ${(0,n.applyTypography)(e.promoDescription.regular.bpLarge)};
    color: ${e.text.default.value};
    margin-bottom: 24px;
    text-align: center;

    ${(0,i.applyStylesForBreakpoints)(p.css`
        ${(0,n.applyTypography)(e.promoDescription.regular.bpSmall)};
        margin-bottom: 16px;
      `,"group2")}
  `};
`,d=p.default.div.withConfig({displayName:"Birmingham.styles__CardStyled",componentId:"sc-6a97699-1"})`
  ${({theme:e,$hideBottomBorder:a=!1})=>p.css`
    position: relative;
    display: grid;
    gap: 12px;

    ${!a&&p.css`
      border-bottom: 1px solid ${e.divider.lowEmphasis.value};
    `};

    &:hover {
      img {
        opacity: 0.8;
      }

      h2 {
        text-decoration: underline;
      }
    }
  `}
`,c=p.default.div.withConfig({displayName:"Birmingham.styles__MediaWrapperStyled",componentId:"sc-6a97699-2"})`
  position: relative;
`,y=p.default.div.withConfig({displayName:"Birmingham.styles__MediaStyled",componentId:"sc-6a97699-3"})`
  height: 100%;
  width: 100%;

  //TODO use mixin
  ${(0,i.applyStylesForBreakpoints)(p.css`
      margin-left: -16px;
      margin-right: -16px;
      width: calc(100% + 32px);
    `,"group2")}

  img {
    aspect-ratio: 16 / 9;
    object-fit: cover;
  }
`,g="birmingham";e.s(["default",0,({description:e,metadata:p,testId:i="",title:n,image:h,href:m,collectionAnalytics:u,isInverse:x,isLiveNow:$,hideBottomBorder:I,linkType:f})=>{let{contentType:b="article"}=p,k=u?`${g}:${u}`:g;return(0,a.jsx)(r.default,{href:m,linkType:f,children:(0,a.jsxs)(d,{"data-testid":`${i}${g}-${b}`,$hideBottomBorder:I,children:[h&&(0,a.jsxs)(c,{"data-testid":"card-media-wrapper",children:[(0,a.jsx)(y,{"data-testid":"card-media",children:(0,a.jsx)(t.default,{...h,cardType:k,isInverse:x})}),(0,a.jsx)(s.default,{contentType:b,type:g})]}),n&&(0,a.jsx)(l.default,{contentType:b,title:n,type:g,isLiveNow:$}),e&&(0,a.jsx)(o,{"data-testid":"card-description",children:e})]})})}],333789)},945578,e=>{e.n(e.i(333789))}]);