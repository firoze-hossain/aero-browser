//! # AeroJS Parser
//!
//! Pure-Rust recursive-descent + Pratt expression parser for ECMAScript.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    boxed::Box,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use crate::js::ast::{BinOp, Expr, Stmt, UnaryOp, VarKind};
use crate::js::lexer::{Token, TokenKind};

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Parser { tokens, pos: 0 }
    }

    pub fn parse_program(&mut self) -> Result<Vec<Stmt>, String> {
        let mut stmts = Vec::new();
        while !self.is_eof() {
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn peek(&self) -> &TokenKind {
        self.tokens
            .get(self.pos)
            .map(|t| &t.kind)
            .unwrap_or(&TokenKind::Eof)
    }

    fn peek_at(&self, offset: usize) -> &TokenKind {
        self.tokens
            .get(self.pos + offset)
            .map(|t| &t.kind)
            .unwrap_or(&TokenKind::Eof)
    }

    fn advance(&mut self) -> TokenKind {
        let k = self.peek().clone();
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
        k
    }

    fn is_eof(&self) -> bool {
        matches!(self.peek(), TokenKind::Eof)
    }

    fn eat_semi(&mut self) {
        if matches!(self.peek(), TokenKind::Semi) {
            self.advance();
        }
    }

    fn expect(&mut self, expected: &TokenKind) -> Result<(), String> {
        if self.peek() == expected {
            self.advance();
            Ok(())
        } else {
            Err(format!("Expected {:?}, got {:?}", expected, self.peek()))
        }
    }

    fn expect_ident(&mut self) -> Result<String, String> {
        match self.advance() {
            TokenKind::Ident(s) => Ok(s),
            other => Err(format!("Expected identifier, got {:?}", other)),
        }
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        match self.peek().clone() {
            TokenKind::Semi => {
                self.advance();
                Ok(Stmt::Empty)
            }
            TokenKind::LBrace => self.parse_block(),
            TokenKind::Let => self.parse_var_decl(VarKind::Let),
            TokenKind::Const => self.parse_var_decl(VarKind::Const),
            TokenKind::Var => self.parse_var_decl(VarKind::Var),
            TokenKind::Function => self.parse_func_decl(false),
            TokenKind::Async => {
                if matches!(self.peek_at(1), TokenKind::Function) {
                    self.advance();
                    self.parse_func_decl(true)
                } else {
                    let expr = self.parse_expr()?;
                    self.eat_semi();
                    Ok(Stmt::Expr(expr))
                }
            }
            TokenKind::Class => self.parse_class_decl(),
            TokenKind::If => self.parse_if(),
            TokenKind::While => self.parse_while(),
            TokenKind::For => self.parse_for(),
            TokenKind::Switch => self.parse_switch(),
            TokenKind::Try => self.parse_try(),
            TokenKind::Throw => {
                self.advance();
                let expr = self.parse_expr()?;
                self.eat_semi();
                Ok(Stmt::Throw(expr))
            }
            TokenKind::Return => {
                self.advance();
                if matches!(
                    self.peek(),
                    TokenKind::Semi | TokenKind::RBrace | TokenKind::Eof
                ) {
                    self.eat_semi();
                    Ok(Stmt::Return(None))
                } else {
                    let expr = self.parse_expr()?;
                    self.eat_semi();
                    Ok(Stmt::Return(Some(expr)))
                }
            }
            TokenKind::Break => {
                self.advance();
                self.eat_semi();
                Ok(Stmt::Break)
            }
            TokenKind::Continue => {
                self.advance();
                self.eat_semi();
                Ok(Stmt::Continue)
            }
            _ => {
                let expr = self.parse_expr()?;
                self.eat_semi();
                Ok(Stmt::Expr(expr))
            }
        }
    }

    fn parse_block(&mut self) -> Result<Stmt, String> {
        self.expect(&TokenKind::LBrace)?;
        let mut stmts = Vec::new();
        while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
            stmts.push(self.parse_stmt()?);
        }
        self.expect(&TokenKind::RBrace)?;
        Ok(Stmt::Block(stmts))
    }

    fn parse_block_vec(&mut self) -> Result<Vec<Stmt>, String> {
        match self.parse_block()? {
            Stmt::Block(v) => Ok(v),
            _ => Ok(Vec::new()),
        }
    }

    fn parse_var_decl(&mut self, kind: VarKind) -> Result<Stmt, String> {
        self.advance();
        let mut decls = Vec::new();
        loop {
            let name = self.expect_ident()?;
            let init = if matches!(self.peek(), TokenKind::Eq) {
                self.advance();
                Some(self.parse_assign_expr()?)
            } else {
                None
            };
            decls.push(Stmt::VarDecl { kind, name, init });
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            } else {
                break;
            }
        }
        self.eat_semi();
        if decls.len() == 1 {
            Ok(decls.into_iter().next().unwrap())
        } else {
            Ok(Stmt::Block(decls))
        }
    }

    fn parse_func_decl(&mut self, is_async: bool) -> Result<Stmt, String> {
        self.expect(&TokenKind::Function)?;
        let name = self.expect_ident()?;
        let params = self.parse_param_list()?;
        let body = self.parse_block_vec()?;
        Ok(Stmt::FuncDecl {
            name,
            params,
            body,
            is_async,
        })
    }

    fn parse_param_list(&mut self) -> Result<Vec<String>, String> {
        self.expect(&TokenKind::LParen)?;
        let mut params = Vec::new();
        while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
            if matches!(self.peek(), TokenKind::Spread) {
                self.advance();
            }
            params.push(self.expect_ident()?);
            if matches!(self.peek(), TokenKind::Eq) {
                // Skip default parameter expression for now
                self.advance();
                let _ = self.parse_assign_expr()?;
            }
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(&TokenKind::RParen)?;
        Ok(params)
    }

    fn parse_class_decl(&mut self) -> Result<Stmt, String> {
        self.expect(&TokenKind::Class)?;
        let name = self.expect_ident()?;
        let super_name = if matches!(self.peek(), TokenKind::Extends) {
            self.advance();
            Some(self.expect_ident()?)
        } else {
            None
        };
        self.expect(&TokenKind::LBrace)?;
        let mut methods = Vec::new();
        while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
            if matches!(self.peek(), TokenKind::Semi) {
                self.advance();
                continue;
            }
            let m_name = self.expect_ident()?;
            let params = self.parse_param_list()?;
            let body = self.parse_block_vec()?;
            methods.push((m_name, params, body));
        }
        self.expect(&TokenKind::RBrace)?;
        Ok(Stmt::ClassDecl {
            name,
            super_name,
            methods,
        })
    }

    fn parse_if(&mut self) -> Result<Stmt, String> {
        self.expect(&TokenKind::If)?;
        self.expect(&TokenKind::LParen)?;
        let cond = self.parse_expr()?;
        self.expect(&TokenKind::RParen)?;
        let then_branch = Box::new(self.parse_stmt()?);
        let else_branch = if matches!(self.peek(), TokenKind::Else) {
            self.advance();
            Some(Box::new(self.parse_stmt()?))
        } else {
            None
        };
        Ok(Stmt::If {
            cond,
            then_branch,
            else_branch,
        })
    }

    fn parse_while(&mut self) -> Result<Stmt, String> {
        self.expect(&TokenKind::While)?;
        self.expect(&TokenKind::LParen)?;
        let cond = self.parse_expr()?;
        self.expect(&TokenKind::RParen)?;
        let body = Box::new(self.parse_stmt()?);
        Ok(Stmt::While { cond, body })
    }

    fn parse_for(&mut self) -> Result<Stmt, String> {
        self.expect(&TokenKind::For)?;
        self.expect(&TokenKind::LParen)?;

        // Check for `for (let/const/var x of/in iterable)`
        if matches!(
            self.peek(),
            TokenKind::Let | TokenKind::Const | TokenKind::Var
        ) && matches!(self.peek_at(2), TokenKind::Of | TokenKind::In)
        {
            self.advance(); // let/const/var
            let name = self.expect_ident()?;
            let is_in = matches!(self.advance(), TokenKind::In);
            let iterable = self.parse_expr()?;
            self.expect(&TokenKind::RParen)?;
            let body = Box::new(self.parse_stmt()?);
            return Ok(Stmt::ForOf {
                name,
                iterable,
                body,
                is_in,
            });
        }

        let init = if matches!(self.peek(), TokenKind::Semi) {
            self.advance();
            None
        } else if matches!(
            self.peek(),
            TokenKind::Let | TokenKind::Const | TokenKind::Var
        ) {
            let kind = match self.advance() {
                TokenKind::Let => VarKind::Let,
                TokenKind::Const => VarKind::Const,
                _ => VarKind::Var,
            };
            let s = self.parse_var_decl_no_kw(kind)?;
            Some(Box::new(s))
        } else {
            let e = self.parse_expr()?;
            self.eat_semi();
            Some(Box::new(Stmt::Expr(e)))
        };

        let cond = if matches!(self.peek(), TokenKind::Semi) {
            None
        } else {
            Some(self.parse_expr()?)
        };
        self.expect(&TokenKind::Semi)?;

        let update = if matches!(self.peek(), TokenKind::RParen) {
            None
        } else {
            Some(self.parse_expr()?)
        };
        self.expect(&TokenKind::RParen)?;
        let body = Box::new(self.parse_stmt()?);
        Ok(Stmt::For {
            init,
            cond,
            update,
            body,
        })
    }

    fn parse_var_decl_no_kw(&mut self, kind: VarKind) -> Result<Stmt, String> {
        let name = self.expect_ident()?;
        let init = if matches!(self.peek(), TokenKind::Eq) {
            self.advance();
            Some(self.parse_assign_expr()?)
        } else {
            None
        };
        self.eat_semi();
        Ok(Stmt::VarDecl { kind, name, init })
    }

    fn parse_switch(&mut self) -> Result<Stmt, String> {
        self.expect(&TokenKind::Switch)?;
        self.expect(&TokenKind::LParen)?;
        let discriminant = self.parse_expr()?;
        self.expect(&TokenKind::RParen)?;
        self.expect(&TokenKind::LBrace)?;
        let mut cases = Vec::new();
        while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
            let test = if matches!(self.peek(), TokenKind::Case) {
                self.advance();
                let e = self.parse_expr()?;
                self.expect(&TokenKind::Colon)?;
                Some(e)
            } else if matches!(self.peek(), TokenKind::Default) {
                self.advance();
                self.expect(&TokenKind::Colon)?;
                None
            } else {
                break;
            };
            let mut body = Vec::new();
            while !matches!(
                self.peek(),
                TokenKind::Case | TokenKind::Default | TokenKind::RBrace | TokenKind::Eof
            ) {
                body.push(self.parse_stmt()?);
            }
            cases.push((test, body));
        }
        self.expect(&TokenKind::RBrace)?;
        Ok(Stmt::Switch {
            discriminant,
            cases,
        })
    }

    fn parse_try(&mut self) -> Result<Stmt, String> {
        self.expect(&TokenKind::Try)?;
        let try_block = self.parse_block_vec()?;
        let (catch_param, catch_block) = if matches!(self.peek(), TokenKind::Catch) {
            self.advance();
            let param = if matches!(self.peek(), TokenKind::LParen) {
                self.advance();
                let p = self.expect_ident()?;
                self.expect(&TokenKind::RParen)?;
                Some(p)
            } else {
                None
            };
            let block = self.parse_block_vec()?;
            (param, Some(block))
        } else {
            (None, None)
        };
        let finally_block = if matches!(self.peek(), TokenKind::Finally) {
            self.advance();
            Some(self.parse_block_vec()?)
        } else {
            None
        };
        Ok(Stmt::Try {
            try_block,
            catch_param,
            catch_block,
            finally_block,
        })
    }

    pub fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_assign_expr()
    }

    fn parse_assign_expr(&mut self) -> Result<Expr, String> {
        // Check single-param arrow function: `x => ...`
        if let TokenKind::Ident(param) = self.peek().clone() {
            if matches!(self.peek_at(1), TokenKind::Arrow) {
                self.advance();
                self.advance();
                return self.parse_arrow_body(vec![param], false);
            }
        }

        let left = self.parse_ternary()?;
        match self.peek().clone() {
            TokenKind::Eq => {
                self.advance();
                let val = self.parse_assign_expr()?;
                Ok(Expr::Assign {
                    target: Box::new(left),
                    value: Box::new(val),
                })
            }
            TokenKind::PlusEq => {
                self.advance();
                let val = self.parse_assign_expr()?;
                Ok(Expr::CompoundAssign {
                    op: BinOp::Add,
                    target: Box::new(left),
                    value: Box::new(val),
                })
            }
            TokenKind::MinusEq => {
                self.advance();
                let val = self.parse_assign_expr()?;
                Ok(Expr::CompoundAssign {
                    op: BinOp::Sub,
                    target: Box::new(left),
                    value: Box::new(val),
                })
            }
            TokenKind::StarEq => {
                self.advance();
                let val = self.parse_assign_expr()?;
                Ok(Expr::CompoundAssign {
                    op: BinOp::Mul,
                    target: Box::new(left),
                    value: Box::new(val),
                })
            }
            TokenKind::SlashEq => {
                self.advance();
                let val = self.parse_assign_expr()?;
                Ok(Expr::CompoundAssign {
                    op: BinOp::Div,
                    target: Box::new(left),
                    value: Box::new(val),
                })
            }
            _ => Ok(left),
        }
    }

    fn parse_arrow_body(&mut self, params: Vec<String>, is_async: bool) -> Result<Expr, String> {
        let body = if matches!(self.peek(), TokenKind::LBrace) {
            self.parse_block_vec()?
        } else {
            let expr = self.parse_assign_expr()?;
            vec![Stmt::Return(Some(expr))]
        };
        Ok(Expr::Function {
            name: None,
            params,
            body,
            is_async,
        })
    }

    fn parse_ternary(&mut self) -> Result<Expr, String> {
        let cond = self.parse_binary(1)?;
        if matches!(self.peek(), TokenKind::Question) {
            self.advance();
            let then_expr = self.parse_assign_expr()?;
            self.expect(&TokenKind::Colon)?;
            let else_expr = self.parse_assign_expr()?;
            Ok(Expr::Ternary {
                cond: Box::new(cond),
                then_expr: Box::new(then_expr),
                else_expr: Box::new(else_expr),
            })
        } else {
            Ok(cond)
        }
    }

    fn binop_prec(tok: &TokenKind) -> Option<(u8, BinOp)> {
        match tok {
            TokenKind::Nullish => Some((1, BinOp::Nullish)),
            TokenKind::OrOr => Some((2, BinOp::Or)),
            TokenKind::AndAnd => Some((3, BinOp::And)),
            TokenKind::BitOr => Some((4, BinOp::BitOr)),
            TokenKind::BitXor => Some((5, BinOp::BitXor)),
            TokenKind::BitAnd => Some((6, BinOp::BitAnd)),
            TokenKind::EqEq => Some((7, BinOp::EqEq)),
            TokenKind::EqEqEq => Some((7, BinOp::EqEqEq)),
            TokenKind::NotEq => Some((7, BinOp::NotEq)),
            TokenKind::NotEqEq => Some((7, BinOp::NotEqEq)),
            TokenKind::Lt => Some((8, BinOp::Lt)),
            TokenKind::Le => Some((8, BinOp::Le)),
            TokenKind::Gt => Some((8, BinOp::Gt)),
            TokenKind::Ge => Some((8, BinOp::Ge)),
            TokenKind::Instanceof => Some((8, BinOp::Instanceof)),
            TokenKind::In => Some((8, BinOp::In)),
            TokenKind::Shl => Some((9, BinOp::Shl)),
            TokenKind::Shr => Some((9, BinOp::Shr)),
            TokenKind::Plus => Some((10, BinOp::Add)),
            TokenKind::Minus => Some((10, BinOp::Sub)),
            TokenKind::Star => Some((11, BinOp::Mul)),
            TokenKind::Slash => Some((11, BinOp::Div)),
            TokenKind::Percent => Some((11, BinOp::Mod)),
            TokenKind::StarStar => Some((12, BinOp::Pow)),
            _ => None,
        }
    }

    fn parse_binary(&mut self, min_prec: u8) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        while let Some((prec, op)) = Self::binop_prec(self.peek()) {
            if prec < min_prec {
                break;
            }
            self.advance();
            let right = self.parse_binary(prec + 1)?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        match self.peek().clone() {
            TokenKind::Minus => {
                self.advance();
                Ok(Expr::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(self.parse_unary()?),
                })
            }
            TokenKind::Plus => {
                self.advance();
                Ok(Expr::Unary {
                    op: UnaryOp::Pos,
                    expr: Box::new(self.parse_unary()?),
                })
            }
            TokenKind::Bang => {
                self.advance();
                Ok(Expr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(self.parse_unary()?),
                })
            }
            TokenKind::BitNot => {
                self.advance();
                Ok(Expr::Unary {
                    op: UnaryOp::BitNot,
                    expr: Box::new(self.parse_unary()?),
                })
            }
            TokenKind::Typeof => {
                self.advance();
                Ok(Expr::Unary {
                    op: UnaryOp::Typeof,
                    expr: Box::new(self.parse_unary()?),
                })
            }
            TokenKind::Void => {
                self.advance();
                Ok(Expr::Unary {
                    op: UnaryOp::Void,
                    expr: Box::new(self.parse_unary()?),
                })
            }
            TokenKind::Await => {
                self.advance();
                Ok(Expr::Await(Box::new(self.parse_unary()?)))
            }
            TokenKind::PlusPlus => {
                self.advance();
                Ok(Expr::Update {
                    target: Box::new(self.parse_unary()?),
                    inc: true,
                    prefix: true,
                })
            }
            TokenKind::MinusMinus => {
                self.advance();
                Ok(Expr::Update {
                    target: Box::new(self.parse_unary()?),
                    inc: false,
                    prefix: true,
                })
            }
            TokenKind::New => {
                self.advance();
                let callee = self.parse_primary()?;
                let args = if matches!(self.peek(), TokenKind::LParen) {
                    self.parse_arg_list()?
                } else {
                    Vec::new()
                };
                Ok(Expr::New {
                    callee: Box::new(callee),
                    args,
                })
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek().clone() {
                TokenKind::Dot => {
                    self.advance();
                    let prop = self.expect_ident_or_kw()?;
                    expr = Expr::Member {
                        object: Box::new(expr),
                        property: prop,
                        optional: false,
                    };
                }
                TokenKind::OptChain => {
                    self.advance();
                    if matches!(self.peek(), TokenKind::LBracket) {
                        self.advance();
                        let idx = self.parse_expr()?;
                        self.expect(&TokenKind::RBracket)?;
                        expr = Expr::Index {
                            object: Box::new(expr),
                            index: Box::new(idx),
                            optional: true,
                        };
                    } else {
                        let prop = self.expect_ident_or_kw()?;
                        expr = Expr::Member {
                            object: Box::new(expr),
                            property: prop,
                            optional: true,
                        };
                    }
                }
                TokenKind::LBracket => {
                    self.advance();
                    let idx = self.parse_expr()?;
                    self.expect(&TokenKind::RBracket)?;
                    expr = Expr::Index {
                        object: Box::new(expr),
                        index: Box::new(idx),
                        optional: false,
                    };
                }
                TokenKind::LParen => {
                    let args = self.parse_arg_list()?;
                    expr = Expr::Call {
                        callee: Box::new(expr),
                        args,
                    };
                }
                TokenKind::PlusPlus => {
                    self.advance();
                    expr = Expr::Update {
                        target: Box::new(expr),
                        inc: true,
                        prefix: false,
                    };
                }
                TokenKind::MinusMinus => {
                    self.advance();
                    expr = Expr::Update {
                        target: Box::new(expr),
                        inc: false,
                        prefix: false,
                    };
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn expect_ident_or_kw(&mut self) -> Result<String, String> {
        match self.advance() {
            TokenKind::Ident(s) => Ok(s),
            TokenKind::Default => Ok("default".to_owned()),
            TokenKind::Delete => Ok("delete".to_owned()),
            TokenKind::In => Ok("in".to_owned()),
            TokenKind::Of => Ok("of".to_owned()),
            TokenKind::Return => Ok("return".to_owned()),
            TokenKind::Typeof => Ok("typeof".to_owned()),
            other => Err(format!("Expected property name, got {:?}", other)),
        }
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Expr>, String> {
        self.expect(&TokenKind::LParen)?;
        let mut args = Vec::new();
        while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
            if matches!(self.peek(), TokenKind::Spread) {
                self.advance();
                args.push(Expr::Spread(Box::new(self.parse_assign_expr()?)));
            } else {
                args.push(self.parse_assign_expr()?);
            }
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(&TokenKind::RParen)?;
        Ok(args)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.advance() {
            TokenKind::Number(n) => Ok(Expr::Number(n)),
            TokenKind::String(s) => Ok(Expr::String(s)),
            TokenKind::Template(s) => Ok(Expr::Template(s)),
            TokenKind::True => Ok(Expr::Bool(true)),
            TokenKind::False => Ok(Expr::Bool(false)),
            TokenKind::Null => Ok(Expr::Null),
            TokenKind::Undefined => Ok(Expr::Undefined),
            TokenKind::This => Ok(Expr::This),
            TokenKind::Ident(s) => Ok(Expr::Ident(s)),
            TokenKind::Function => {
                let name = if let TokenKind::Ident(n) = self.peek().clone() {
                    self.advance();
                    Some(n)
                } else {
                    None
                };
                let params = self.parse_param_list()?;
                let body = self.parse_block_vec()?;
                Ok(Expr::Function {
                    name,
                    params,
                    body,
                    is_async: false,
                })
            }
            TokenKind::LBracket => {
                let mut items = Vec::new();
                while !matches!(self.peek(), TokenKind::RBracket | TokenKind::Eof) {
                    if matches!(self.peek(), TokenKind::Spread) {
                        self.advance();
                        items.push(Expr::Spread(Box::new(self.parse_assign_expr()?)));
                    } else {
                        items.push(self.parse_assign_expr()?);
                    }
                    if matches!(self.peek(), TokenKind::Comma) {
                        self.advance();
                    } else {
                        break;
                    }
                }
                self.expect(&TokenKind::RBracket)?;
                Ok(Expr::Array(items))
            }
            TokenKind::LBrace => {
                let mut props = Vec::new();
                while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
                    let key = match self.advance() {
                        TokenKind::Ident(k) | TokenKind::String(k) => k,
                        TokenKind::Number(n) => format!("{}", n),
                        other => return Err(format!("Invalid object key {:?}", other)),
                    };
                    let val = if matches!(self.peek(), TokenKind::Colon) {
                        self.advance();
                        self.parse_assign_expr()?
                    } else {
                        // Shorthand `{ a }`
                        Expr::Ident(key.clone())
                    };
                    props.push((key, val));
                    if matches!(self.peek(), TokenKind::Comma) {
                        self.advance();
                    } else {
                        break;
                    }
                }
                self.expect(&TokenKind::RBrace)?;
                Ok(Expr::Object(props))
            }
            TokenKind::LParen => {
                // Check for arrow function `(a, b) => ...` or `() => ...`
                let saved = self.pos;
                if let Some(params) = self.try_parse_arrow_params() {
                    if matches!(self.peek(), TokenKind::Arrow) {
                        self.advance();
                        return self.parse_arrow_body(params, false);
                    }
                }
                self.pos = saved;
                let expr = self.parse_expr()?;
                self.expect(&TokenKind::RParen)?;
                Ok(expr)
            }
            other => Err(format!("Unexpected token {:?}", other)),
        }
    }

    fn try_parse_arrow_params(&mut self) -> Option<Vec<String>> {
        let mut params = Vec::new();
        while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
            if matches!(self.peek(), TokenKind::Spread) {
                self.advance();
            }
            if let TokenKind::Ident(name) = self.peek().clone() {
                self.advance();
                params.push(name);
            } else {
                return None;
            }
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
            } else {
                break;
            }
        }
        if matches!(self.peek(), TokenKind::RParen) {
            self.advance();
            Some(params)
        } else {
            None
        }
    }
}
