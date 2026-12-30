//! Temporal Core + `icu_calendar` multi-calendar backing for `aero-js`.

use alloc::format;
use alloc::string::{String, ToString};

use crate::heap::GcHeap;
use crate::interp::Vm;
use crate::object::PropAttrs;
use crate::realm::Realm;
use crate::string::JsString;
use crate::value::Value;

#[cfg(feature = "icu")]
fn parse_cal_kind(cal_id: &str) -> Option<icu_calendar::AnyCalendarKind> {
    use icu_calendar::AnyCalendarKind;
    match cal_id.trim().to_ascii_lowercase().as_str() {
        "iso8601" => Some(AnyCalendarKind::Iso),
        "gregory" | "gregorian" => Some(AnyCalendarKind::Gregorian),
        "buddhist" => Some(AnyCalendarKind::Buddhist),
        "chinese" => Some(AnyCalendarKind::Chinese),
        "coptic" => Some(AnyCalendarKind::Coptic),
        "dangi" => Some(AnyCalendarKind::Dangi),
        "ethioaa" | "ethiopic-amete-alem" => Some(AnyCalendarKind::EthiopianAmeteAlem),
        "ethiopic" => Some(AnyCalendarKind::Ethiopian),
        "hebrew" => Some(AnyCalendarKind::Hebrew),
        "indian" => Some(AnyCalendarKind::Indian),
        "islamic-civil" | "islamicc" => Some(AnyCalendarKind::HijriTabularTypeIIFriday),
        "islamic-tbla" => Some(AnyCalendarKind::HijriTabularTypeIIThursday),
        "islamic-umalqura" | "islamic" => Some(AnyCalendarKind::HijriUmmAlQura),
        "japanese" => Some(AnyCalendarKind::Japanese),
        "persian" => Some(AnyCalendarKind::Persian),
        "roc" => Some(AnyCalendarKind::Roc),
        _ => None,
    }
}

#[cfg(feature = "icu")]
fn canonical_cal_id(cal_id: &str) -> Option<&'static str> {
    match cal_id.trim().to_ascii_lowercase().as_str() {
        "iso8601" => Some("iso8601"),
        "gregory" | "gregorian" => Some("gregory"),
        "buddhist" => Some("buddhist"),
        "chinese" => Some("chinese"),
        "coptic" => Some("coptic"),
        "dangi" => Some("dangi"),
        "ethioaa" | "ethiopic-amete-alem" => Some("ethioaa"),
        "ethiopic" => Some("ethiopic"),
        "hebrew" => Some("hebrew"),
        "indian" => Some("indian"),
        "islamic-civil" | "islamicc" => Some("islamic-civil"),
        "islamic-tbla" => Some("islamic-tbla"),
        "islamic-umalqura" => Some("islamic-umalqura"),
        "islamic" => Some("islamic-umalqura"),
        "japanese" => Some("japanese"),
        "persian" => Some("persian"),
        "roc" => Some("roc"),
        _ => None,
    }
}

fn arg_i32(vm: &mut Vm, args: &[Value], idx: usize) -> i32 {
    args.get(idx)
        .copied()
        .map(|v| vm.to_number(v) as i32)
        .unwrap_or(0)
}

fn arg_str(vm: &mut Vm, args: &[Value], idx: usize) -> String {
    args.get(idx)
        .copied()
        .and_then(|v| super::to_string_or_throw(vm, v).ok())
        .unwrap_or_default()
}

fn temporal_cal_info(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let y = arg_i32(vm, args, 0);
    let m = arg_i32(vm, args, 1).clamp(1, 12) as u8;
    let d = arg_i32(vm, args, 2).clamp(1, 31) as u8;
    let cal_raw = arg_str(vm, args, 3);

    #[cfg(feature = "icu")]
    {
        let Some(kind) = parse_cal_kind(&cal_raw) else {
            return Err(vm.make_range_error(&format!("Unknown calendar: {cal_raw}")));
        };
        let canon = canonical_cal_id(&cal_raw).unwrap_or("iso8601");
        let iso = icu_calendar::Date::try_new_iso(y, m, d)
            .map_err(|_| vm.make_range_error("Invalid ISO date"))?;
        let cal = icu_calendar::AnyCalendar::new(kind);
        let dt = iso.to_calendar(cal);
        let yi = dt.year();
        let era = yi.era().map(|e| e.era.as_str().to_string());
        let era_year = yi.era().map(|e| e.year);
        let ext_year = yi.extended_year();
        let month_ord = dt.month().ordinal;
        let month_code = dt.month().to_input().code().0.as_str().to_string();
        let day = dt.day_of_month().0;
        let days_in_month = dt.days_in_month();
        let days_in_year = dt.days_in_year();
        let months_in_year = dt.months_in_year();
        let in_leap = dt.is_in_leap_year();
        let dow = match dt.weekday() {
            icu_calendar::types::Weekday::Monday => 1,
            icu_calendar::types::Weekday::Tuesday => 2,
            icu_calendar::types::Weekday::Wednesday => 3,
            icu_calendar::types::Weekday::Thursday => 4,
            icu_calendar::types::Weekday::Friday => 5,
            icu_calendar::types::Weekday::Saturday => 6,
            icu_calendar::types::Weekday::Sunday => 7,
        };
        let doy = dt.day_of_year().0;
        let era_json = match era {
            Some(e) => format!("\"{}\"", e.replace('"', "\\\"")),
            None => "undefined".to_string(),
        };
        let era_year_json = match era_year {
            Some(ey) => format!("{ey}"),
            None => "null".to_string(),
        };
        let json = format!(
            "{{\"calendarId\":\"{canon}\",\"era\":{},\"eraYear\":{era_year_json},\"year\":{ext_year},\"month\":{month_ord},\"monthCode\":\"{month_code}\",\"day\":{day},\"daysInMonth\":{days_in_month},\"daysInYear\":{days_in_year},\"monthsInYear\":{months_in_year},\"inLeapYear\":{in_leap},\"dayOfWeek\":{dow},\"dayOfYear\":{doy}}}",
            if era_json == "undefined" { "null".to_string() } else { era_json }
        );
        return Ok(JsString::from_str_alloc(&mut vm.heap, &json).as_value());
    }

    #[cfg(not(feature = "icu"))]
    {
        let _ = (y, m, d, cal_raw);
        Err(vm.make_range_error("ICU calendar support not enabled"))
    }
}

fn temporal_cal_add(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let y = arg_i32(vm, args, 0);
    let m = arg_i32(vm, args, 1).clamp(1, 12) as u8;
    let d = arg_i32(vm, args, 2).clamp(1, 31) as u8;
    let cal_raw = arg_str(vm, args, 3);
    let add_y = arg_i32(vm, args, 4);
    let add_m = arg_i32(vm, args, 5);
    let add_w = arg_i32(vm, args, 6);
    let add_d = arg_i32(vm, args, 7);
    let overflow_str = arg_str(vm, args, 8);

    #[cfg(feature = "icu")]
    {
        let Some(kind) = parse_cal_kind(&cal_raw) else {
            return Err(vm.make_range_error(&format!("Unknown calendar: {cal_raw}")));
        };
        let iso = icu_calendar::Date::try_new_iso(y, m, d)
            .map_err(|_| vm.make_range_error("Invalid ISO date"))?;
        let cal = icu_calendar::AnyCalendar::new(kind);
        let mut dt = iso.to_calendar(cal);
        let mut opts = icu_calendar::options::DateAddOptions::default();
        opts.overflow = Some(if overflow_str == "reject" {
            icu_calendar::options::Overflow::Reject
        } else {
            icu_calendar::options::Overflow::Constrain
        });
        for dur in [
            icu_calendar::types::DateDuration::for_years(add_y),
            icu_calendar::types::DateDuration::for_months(add_m),
            icu_calendar::types::DateDuration::for_weeks(add_w),
            icu_calendar::types::DateDuration::for_days(add_d),
        ] {
            dt.try_add_with_options(dur, opts)
                .map_err(|_| vm.make_range_error("Date arithmetic overflow"))?;
        }
        let out_iso = dt.to_calendar(icu_calendar::Iso);
        let res = format!(
            "{:04}-{:02}-{:02}",
            out_iso.year().extended_year(),
            out_iso.month().ordinal,
            out_iso.day_of_month().0
        );
        return Ok(JsString::from_str_alloc(&mut vm.heap, &res).as_value());
    }

    #[cfg(not(feature = "icu"))]
    {
        let _ = (y, m, d, cal_raw, add_y, add_m, add_w, add_d, overflow_str);
        Err(vm.make_range_error("ICU calendar support not enabled"))
    }
}

fn temporal_cal_from_fields(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let cal_raw = arg_str(vm, args, 0);
    let era = arg_str(vm, args, 1);
    let has_era_year = !args.get(2).copied().unwrap_or(Value::UNDEFINED).is_nullish();
    let era_year = arg_i32(vm, args, 2);
    let has_year = !args.get(3).copied().unwrap_or(Value::UNDEFINED).is_nullish();
    let year = arg_i32(vm, args, 3);
    let has_month = !args.get(4).copied().unwrap_or(Value::UNDEFINED).is_nullish();
    let month = arg_i32(vm, args, 4).max(1) as u8;
    let month_code = arg_str(vm, args, 5);
    let day = arg_i32(vm, args, 6).max(1) as u8;
    let overflow_str = arg_str(vm, args, 7);

    #[cfg(feature = "icu")]
    {
        let Some(kind) = parse_cal_kind(&cal_raw) else {
            return Err(vm.make_range_error(&format!("Unknown calendar: {cal_raw}")));
        };
        let cal = icu_calendar::AnyCalendar::new(kind);
        let mut fields = icu_calendar::types::DateFields::default();
        if !era.is_empty() {
            fields.era = Some(era.as_bytes());
        }
        if has_era_year {
            fields.era_year = Some(era_year);
        }
        if has_year {
            if era.is_empty() && !has_era_year && cal_raw.eq_ignore_ascii_case("roc") {
                fields.era = Some(b"roc");
                fields.era_year = Some(year);
            } else {
                fields.extended_year = Some(year);
            }
        }
        if has_month {
            fields.ordinal_month = Some(month);
        }
        if !month_code.is_empty() {
            fields.month_code = Some(month_code.as_bytes());
        }
        fields.day = Some(day);
        let mut opts = icu_calendar::options::DateFromFieldsOptions::default();
        opts.overflow = Some(if overflow_str == "reject" {
            icu_calendar::options::Overflow::Reject
        } else {
            icu_calendar::options::Overflow::Constrain
        });
        let dt = icu_calendar::Date::try_from_fields(fields, opts, cal)
            .map_err(|_| vm.make_range_error("Invalid calendar date fields"))?;
        let out_iso = dt.to_calendar(icu_calendar::Iso);
        let res = format!(
            "{:04}-{:02}-{:02}",
            out_iso.year().extended_year(),
            out_iso.month().ordinal,
            out_iso.day_of_month().0
        );
        return Ok(JsString::from_str_alloc(&mut vm.heap, &res).as_value());
    }

    #[cfg(not(feature = "icu"))]
    {
        let _ = (cal_raw, era, has_era_year, era_year, has_year, year, has_month, month, month_code, day, overflow_str);
        Err(vm.make_range_error("ICU calendar support not enabled"))
    }
}

fn temporal_cal_canon(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let cal_raw = arg_str(vm, args, 0);
    let cal_slice = if let Some(pos) = cal_raw.find("[u-ca=") {
        let rest = &cal_raw[pos + 6..];
        rest.split(']').next().unwrap_or(&cal_raw)
    } else if cal_raw.contains('[') && cal_raw.contains('T') {
        "iso8601"
    } else {
        cal_raw.as_str()
    };
    #[cfg(feature = "icu")]
    {
        let Some(c) = canonical_cal_id(cal_slice) else {
            return Err(vm.make_range_error(&format!("Unknown calendar: {cal_raw}")));
        };
        return Ok(JsString::from_str_alloc(&mut vm.heap, c).as_value());
    }
    #[cfg(not(feature = "icu"))]
    {
        let _ = (&cal_raw, cal_slice);
        Ok(JsString::from_str_alloc(&mut vm.heap, "iso8601").as_value())
    }
}

fn temporal_cal_until(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let y1 = arg_i32(vm, args, 0);
    let m1 = arg_i32(vm, args, 1).clamp(1, 12) as u8;
    let d1 = arg_i32(vm, args, 2).clamp(1, 31) as u8;
    let y2 = arg_i32(vm, args, 3);
    let m2 = arg_i32(vm, args, 4).clamp(1, 12) as u8;
    let d2 = arg_i32(vm, args, 5).clamp(1, 31) as u8;
    let cal_raw = arg_str(vm, args, 6);
    let lu_raw = arg_str(vm, args, 7);

    #[cfg(feature = "icu")]
    {
        let Some(kind) = parse_cal_kind(&cal_raw) else {
            return Err(vm.make_range_error(&format!("Unknown calendar: {cal_raw}")));
        };
        let iso1 = icu_calendar::Date::try_new_iso(y1, m1, d1)
            .map_err(|_| vm.make_range_error("Invalid ISO date 1"))?;
        let iso2 = icu_calendar::Date::try_new_iso(y2, m2, d2)
            .map_err(|_| vm.make_range_error("Invalid ISO date 2"))?;
        let dt1 = iso1.to_calendar(icu_calendar::AnyCalendar::new(kind));
        let dt2 = iso2.to_calendar(icu_calendar::AnyCalendar::new(kind));
        let mut opts = icu_calendar::options::DateDifferenceOptions::default();
        opts.largest_unit = Some(match lu_raw.as_str() {
            "year" | "years" => icu_calendar::options::DateDurationUnit::Years,
            "month" | "months" => icu_calendar::options::DateDurationUnit::Months,
            "week" | "weeks" => icu_calendar::options::DateDurationUnit::Weeks,
            _ => icu_calendar::options::DateDurationUnit::Days,
        });
        let dur = dt1
            .try_until_with_options(&dt2, opts)
            .map_err(|_| vm.make_range_error("Calendar mismatch"))?;
        let sign: i32 = if dur.is_negative { -1 } else { 1 };
        let json = format!(
            "{{\"years\":{},\"months\":{},\"weeks\":{},\"days\":{}}}",
            sign * (dur.years as i32),
            sign * (dur.months as i32),
            sign * (dur.weeks as i32),
            sign * (dur.days as i32),
        );
        return Ok(JsString::from_str_alloc(&mut vm.heap, &json).as_value());
    }

    #[cfg(not(feature = "icu"))]
    {
        let _ = (y1, m1, d1, y2, m2, d2, cal_raw, lu_raw);
        Err(vm.make_range_error("ICU calendar support not enabled"))
    }
}

pub fn install_temporal(realm: &mut Realm, heap: &mut GcHeap) {
    let f_info = realm.register_native_fn(heap, temporal_cal_info, "__aeroTemporalCalInfo", 4).as_value();
    let f_add = realm.register_native_fn(heap, temporal_cal_add, "__aeroTemporalCalAdd", 9).as_value();
    let f_from = realm.register_native_fn(heap, temporal_cal_from_fields, "__aeroTemporalCalFromFields", 8).as_value();
    let f_canon = realm.register_native_fn(heap, temporal_cal_canon, "__aeroTemporalCalCanon", 1).as_value();
    let f_until = realm.register_native_fn(heap, temporal_cal_until, "__aeroTemporalCalUntil", 8).as_value();
    let attrs = PropAttrs::CONFIGURABLE;
    realm.define_prop_with_attrs(realm.global, "__aeroTemporalCalInfo", Some(f_info), attrs);
    realm.define_prop_with_attrs(realm.global, "__aeroTemporalCalAdd", Some(f_add), attrs);
    realm.define_prop_with_attrs(realm.global, "__aeroTemporalCalFromFields", Some(f_from), attrs);
    realm.define_prop_with_attrs(realm.global, "__aeroTemporalCalCanon", Some(f_canon), attrs);
    realm.define_prop_with_attrs(realm.global, "__aeroTemporalCalUntil", Some(f_until), attrs);
}

pub const TEMPORAL_BOOTSTRAP_JS: &str = r#"
(function(global) {
    if (typeof global.Temporal === 'object' && global.Temporal) return;

    function pad2(n) { return (n < 10 ? '0' : '') + (n | 0); }
    function pad4(n) {
        let neg = n < 0;
        let a = Math.abs(n | 0);
        let s = '' + a;
        while (s.length < 4) s = '0' + s;
        return (neg ? '-' : '') + s;
    }
    function isFiniteNum(v) { return typeof v === 'number' && Number.isFinite(v); }
    function checkFiniteFields(obj, keys) {
        for (let k of keys) {
            if (obj[k] !== undefined && obj[k] !== null) {
                let n = Number(obj[k]);
                if (!Number.isFinite(n)) throw new RangeError('Temporal field ' + k + ' must be finite');
            }
        }
    }
    function parseIsoDateStr(s) {
        let str = '' + s;
        let cal = 'iso8601';
        let uIdx = str.indexOf('[u-ca=');
        if (uIdx >= 0) {
            let end = str.indexOf(']', uIdx);
            if (end > uIdx) cal = str.slice(uIdx + 6, end);
        }
        let m = str.match(/^([+-]?\d{1,6})-(\d{1,2})-(\d{1,2})/);
        if (!m) throw new RangeError('Invalid ISO date string: ' + str);
        return {
            year: parseInt(m[1], 10),
            month: parseInt(m[2], 10),
            day: parseInt(m[3], 10),
            calendarId: __aeroTemporalCalCanon(cal)
        };
    }
    function parseIsoTimeStr(s) {
        let str = '' + s;
        let tIdx = str.indexOf('T');
        let sub = tIdx >= 0 ? str.slice(tIdx + 1) : str;
        let m = sub.match(/^(\d{2}):(\d{2})(?::(\d{2})(?:\.(\d+))?)?/);
        if (!m) throw new RangeError('Invalid ISO time string: ' + str);
        let frac = (m[4] || '') + '000000000';
        return {
            hour: parseInt(m[1], 10),
            minute: parseInt(m[2], 10),
            second: m[3] ? parseInt(m[3], 10) : 0,
            millisecond: parseInt(frac.slice(0, 3), 10),
            microsecond: parseInt(frac.slice(3, 6), 10),
            nanosecond: parseInt(frac.slice(6, 9), 10)
        };
    }
    function isoEpochDays(y, m, d) {
        return Math.floor(Date.UTC(y, m - 1, d) / 86400000);
    }
    function isoFromEpochDays(days) {
        let dt = new Date(days * 86400000);
        return { year: dt.getUTCFullYear(), month: dt.getUTCMonth() + 1, day: dt.getUTCDate() };
    }

    class Duration {
        constructor(y = 0, mo = 0, w = 0, d = 0, h = 0, mi = 0, s = 0, ms = 0, us = 0, ns = 0) {
            this.years = y | 0; this.months = mo | 0; this.weeks = w | 0; this.days = d | 0;
            this.hours = h | 0; this.minutes = mi | 0; this.seconds = s | 0;
            this.milliseconds = ms | 0; this.microseconds = us | 0; this.nanoseconds = ns | 0;
        }
        static from(item) {
            if (item instanceof Duration) return new Duration(item.years, item.months, item.weeks, item.days, item.hours, item.minutes, item.seconds, item.milliseconds, item.microseconds, item.nanoseconds);
            if (typeof item === 'string') {
                let m = item.match(/^([+-])?P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)(?:\.(\d+))?S)?)?$/);
                if (!m) throw new RangeError('Invalid Duration string: ' + item);
                let sign = m[1] === '-' ? -1 : 1;
                let frac = ((m[9] || '') + '000000000').slice(0, 9);
                return new Duration(
                    sign * (+(m[2] || 0)), sign * (+(m[3] || 0)), sign * (+(m[4] || 0)), sign * (+(m[5] || 0)),
                    sign * (+(m[6] || 0)), sign * (+(m[7] || 0)), sign * (+(m[8] || 0)),
                    sign * (+frac.slice(0, 3)), sign * (+frac.slice(3, 6)), sign * (+frac.slice(6, 9))
                );
            }
            if (item && typeof item === 'object') {
                checkFiniteFields(item, ['years','months','weeks','days','hours','minutes','seconds','milliseconds','microseconds','nanoseconds']);
                return new Duration(
                    item.years || 0, item.months || 0, item.weeks || 0, item.days || 0,
                    item.hours || 0, item.minutes || 0, item.seconds || 0,
                    item.milliseconds || 0, item.microseconds || 0, item.nanoseconds || 0
                );
            }
            throw new TypeError('Invalid Duration');
        }
        get sign() {
            let vals = [this.years, this.months, this.weeks, this.days, this.hours, this.minutes, this.seconds, this.milliseconds, this.microseconds, this.nanoseconds];
            for (let v of vals) { if (v > 0) return 1; if (v < 0) return -1; }
            return 0;
        }
        get blank() { return this.sign === 0; }
        negated() { return new Duration(-this.years, -this.months, -this.weeks, -this.days, -this.hours, -this.minutes, -this.seconds, -this.milliseconds, -this.microseconds, -this.nanoseconds); }
        abs() { return new Duration(Math.abs(this.years), Math.abs(this.months), Math.abs(this.weeks), Math.abs(this.days), Math.abs(this.hours), Math.abs(this.minutes), Math.abs(this.seconds), Math.abs(this.milliseconds), Math.abs(this.microseconds), Math.abs(this.nanoseconds)); }
        with(fields) {
            return Duration.from({
                years: fields.years !== undefined ? fields.years : this.years,
                months: fields.months !== undefined ? fields.months : this.months,
                weeks: fields.weeks !== undefined ? fields.weeks : this.weeks,
                days: fields.days !== undefined ? fields.days : this.days,
                hours: fields.hours !== undefined ? fields.hours : this.hours,
                minutes: fields.minutes !== undefined ? fields.minutes : this.minutes,
                seconds: fields.seconds !== undefined ? fields.seconds : this.seconds,
                milliseconds: fields.milliseconds !== undefined ? fields.milliseconds : this.milliseconds,
                microseconds: fields.microseconds !== undefined ? fields.microseconds : this.microseconds,
                nanoseconds: fields.nanoseconds !== undefined ? fields.nanoseconds : this.nanoseconds
            });
        }
        toString() {
            let s = this.sign < 0 ? '-' : '';
            let d = this.abs();
            let out = s + 'P';
            if (d.years) out += d.years + 'Y';
            if (d.months) out += d.months + 'M';
            if (d.weeks) out += d.weeks + 'W';
            if (d.days) out += d.days + 'D';
            if (d.hours || d.minutes || d.seconds || d.milliseconds || d.microseconds || d.nanoseconds || out === s + 'P') {
                out += 'T';
                if (d.hours) out += d.hours + 'H';
                if (d.minutes) out += d.minutes + 'M';
                if (d.seconds || d.milliseconds || d.microseconds || d.nanoseconds || out.endsWith('T')) {
                    let frac = ('000' + d.milliseconds).slice(-3) + ('000' + d.microseconds).slice(-3) + ('000' + d.nanoseconds).slice(-3);
                    frac = frac.replace(/0+$/, '');
                    out += d.seconds + (frac ? '.' + frac : '') + 'S';
                }
            }
            return out;
        }
    }

    class PlainDate {
        constructor(isoYear, isoMonth, isoDay, calendar = 'iso8601') {
            if (!isFiniteNum(isoYear) || !isFiniteNum(isoMonth) || !isFiniteNum(isoDay)) {
                throw new RangeError('PlainDate arguments must be finite');
            }
            this.__isoYear = Math.trunc(isoYear);
            this.__isoMonth = Math.trunc(isoMonth);
            this.__isoDay = Math.trunc(isoDay);
            this.__cal = __aeroTemporalCalCanon('' + calendar);
            this.__infoCache = null;
        }
        __info() {
            if (!this.__infoCache) {
                this.__infoCache = JSON.parse(__aeroTemporalCalInfo(this.__isoYear, this.__isoMonth, this.__isoDay, this.__cal));
            }
            return this.__infoCache;
        }
        static from(item, opts) {
            let overflow = (opts && opts.overflow) || 'constrain';
            if (overflow !== 'constrain' && overflow !== 'reject') throw new RangeError('Invalid overflow');
            if (item instanceof PlainDate) return new PlainDate(item.__isoYear, item.__isoMonth, item.__isoDay, item.__cal);
            if (typeof item === 'string') {
                let p = parseIsoDateStr(item);
                return new PlainDate(p.year, p.month, p.day, p.calendarId);
            }
            if (item && typeof item === 'object') {
                checkFiniteFields(item, ['year', 'eraYear', 'month', 'day']);
                let cal = __aeroTemporalCalCanon(item.calendar ? '' + item.calendar : 'iso8601');
                if (cal === 'iso8601') {
                    if (item.year === undefined || item.month === undefined || item.day === undefined) {
                        throw new TypeError('Missing year/month/day');
                    }
                    let y = Math.trunc(item.year), m = Math.trunc(item.month), d = Math.trunc(item.day);
                    if (overflow === 'reject' && (m < 1 || m > 12 || d < 1 || d > 31)) throw new RangeError('Date out of range');
                    return new PlainDate(y, Math.min(12, Math.max(1, m)), Math.min(31, Math.max(1, d)), cal);
                }
                let isoStr = __aeroTemporalCalFromFields(
                    cal,
                    item.era || '',
                    item.eraYear !== undefined ? Math.trunc(item.eraYear) : null,
                    item.year !== undefined ? Math.trunc(item.year) : null,
                    item.month !== undefined ? Math.trunc(item.month) : null,
                    item.monthCode || '',
                    item.day !== undefined ? Math.trunc(item.day) : 1,
                    overflow
                );
                let p = parseIsoDateStr(isoStr);
                return new PlainDate(p.year, p.month, p.day, cal);
            }
            throw new TypeError('Invalid PlainDate.from argument');
        }
        static compare(a, b) {
            let da = PlainDate.from(a), db = PlainDate.from(b);
            if (da.__isoYear !== db.__isoYear) return da.__isoYear < db.__isoYear ? -1 : 1;
            if (da.__isoMonth !== db.__isoMonth) return da.__isoMonth < db.__isoMonth ? -1 : 1;
            if (da.__isoDay !== db.__isoDay) return da.__isoDay < db.__isoDay ? -1 : 1;
            return 0;
        }
        get calendarId() { return this.__cal; }
        get era() { let e = this.__info().era; return e === null ? undefined : e; }
        get eraYear() { let e = this.__info().eraYear; return e === null ? undefined : e; }
        get year() { return this.__info().year; }
        get month() { return this.__info().month; }
        get monthCode() { return this.__info().monthCode; }
        get day() { return this.__info().day; }
        get dayOfWeek() { return this.__info().dayOfWeek; }
        get dayOfYear() { return this.__info().dayOfYear; }
        get daysInMonth() { return this.__info().daysInMonth; }
        get daysInYear() { return this.__info().daysInYear; }
        get monthsInYear() { return this.__info().monthsInYear; }
        get inLeapYear() { return this.__info().inLeapYear; }
        add(dur, opts) {
            let d = Duration.from(dur);
            let overflow = (opts && opts.overflow) || 'constrain';
            let isoStr = __aeroTemporalCalAdd(this.__isoYear, this.__isoMonth, this.__isoDay, this.__cal, d.years, d.months, d.weeks, d.days, overflow);
            let p = parseIsoDateStr(isoStr);
            return new PlainDate(p.year, p.month, p.day, this.__cal);
        }
        subtract(dur, opts) {
            return this.add(Duration.from(dur).negated(), opts);
        }
        with(fields, opts) {
            let overflow = (opts && opts.overflow) || 'constrain';
            checkFiniteFields(fields, ['year', 'eraYear', 'month', 'day']);
            let hasYear = fields.year !== undefined;
            let hasEra = fields.era !== undefined || fields.eraYear !== undefined;
            let hasMonth = fields.month !== undefined;
            let hasMonthCode = fields.monthCode !== undefined;
            let merged = {
                calendar: this.__cal,
                era: hasYear ? undefined : (fields.era !== undefined ? fields.era : this.era),
                eraYear: hasYear ? undefined : (fields.eraYear !== undefined ? fields.eraYear : this.eraYear),
                year: (hasEra || (!hasYear && this.era !== undefined)) ? undefined : (hasYear ? fields.year : this.year),
                month: hasMonthCode ? undefined : (hasMonth ? fields.month : (!hasMonthCode ? this.month : undefined)),
                monthCode: hasMonth ? undefined : (hasMonthCode ? fields.monthCode : undefined),
                day: fields.day !== undefined ? fields.day : this.day
            };
            return PlainDate.from(merged, { overflow });
        }
        withCalendar(cal) {
            return new PlainDate(this.__isoYear, this.__isoMonth, this.__isoDay, __aeroTemporalCalCanon('' + cal));
        }
        until(other, opts) {
            let o = PlainDate.from(other);
            let lu = (opts && opts.largestUnit) || 'day';
            let r = JSON.parse(__aeroTemporalCalUntil(this.__isoYear, this.__isoMonth, this.__isoDay, o.__isoYear, o.__isoMonth, o.__isoDay, this.__cal, lu));
            return new Duration(r.years, r.months, r.weeks, r.days);
        }
        since(other, opts) {
            return PlainDate.from(other).until(this, opts);
        }
        equals(other) {
            let o = PlainDate.from(other);
            return this.__isoYear === o.__isoYear && this.__isoMonth === o.__isoMonth && this.__isoDay === o.__isoDay && this.__cal === o.__cal;
        }
        toPlainDateTime(pt) {
            let t = pt ? PlainTime.from(pt) : new PlainTime(0, 0, 0, 0, 0, 0);
            return new PlainDateTime(this.__isoYear, this.__isoMonth, this.__isoDay, t.hour, t.minute, t.second, t.millisecond, t.microsecond, t.nanosecond, this.__cal);
        }
        toString(opts) {
            let cn = (opts && opts.calendarName) || 'auto';
            let base = pad4(this.__isoYear) + '-' + pad2(this.__isoMonth) + '-' + pad2(this.__isoDay);
            if (cn === 'never' || (cn === 'auto' && this.__cal === 'iso8601')) return base;
            return base + '[u-ca=' + this.__cal + ']';
        }
        toLocaleString(locales, opts) {
            let d = new Date(Date.UTC(this.__isoYear, this.__isoMonth - 1, this.__isoDay, 12, 0, 0));
            let fmtOpts = Object.assign({ timeZone: 'UTC' }, opts || {});
            return new Intl.DateTimeFormat(locales, fmtOpts).format(d);
        }
        toJSON() { return this.toString(); }
        valueOf() { throw new TypeError('Cannot convert Temporal.PlainDate to primitive'); }
    }

    class PlainTime {
        constructor(h = 0, mi = 0, s = 0, ms = 0, us = 0, ns = 0) {
            this.hour = Math.trunc(h); this.minute = Math.trunc(mi); this.second = Math.trunc(s);
            this.millisecond = Math.trunc(ms); this.microsecond = Math.trunc(us); this.nanosecond = Math.trunc(ns);
        }
        static from(item) {
            if (item instanceof PlainTime) return new PlainTime(item.hour, item.minute, item.second, item.millisecond, item.microsecond, item.nanosecond);
            if (typeof item === 'string') { let t = parseIsoTimeStr(item); return new PlainTime(t.hour, t.minute, t.second, t.millisecond, t.microsecond, t.nanosecond); }
            if (item && typeof item === 'object') {
                checkFiniteFields(item, ['hour','minute','second','millisecond','microsecond','nanosecond']);
                return new PlainTime(item.hour || 0, item.minute || 0, item.second || 0, item.millisecond || 0, item.microsecond || 0, item.nanosecond || 0);
            }
            throw new TypeError('Invalid PlainTime');
        }
        toString() {
            return pad2(this.hour) + ':' + pad2(this.minute) + ':' + pad2(this.second);
        }
        toLocaleString(locales, opts) {
            let d = new Date(Date.UTC(1970, 0, 1, this.hour, this.minute, this.second, this.millisecond));
            let fmtOpts = Object.assign({ timeZone: 'UTC', hour: 'numeric', minute: 'numeric', second: 'numeric' }, opts || {});
            return new Intl.DateTimeFormat(locales, fmtOpts).format(d);
        }
        toJSON() { return this.toString(); }
    }

    class PlainDateTime {
        constructor(y, mo, d, h = 0, mi = 0, s = 0, ms = 0, us = 0, ns = 0, cal = 'iso8601') {
            this.__date = new PlainDate(y, mo, d, cal);
            this.__time = new PlainTime(h, mi, s, ms, us, ns);
        }
        static from(item, opts) {
            if (item instanceof PlainDateTime) return new PlainDateTime(item.__date.__isoYear, item.__date.__isoMonth, item.__date.__isoDay, item.__time.hour, item.__time.minute, item.__time.second, item.__time.millisecond, item.__time.microsecond, item.__time.nanosecond, item.__date.__cal);
            if (typeof item === 'string') {
                let d = parseIsoDateStr(item);
                let t = item.indexOf('T') >= 0 ? parseIsoTimeStr(item) : { hour: 0, minute: 0, second: 0, millisecond: 0, microsecond: 0, nanosecond: 0 };
                return new PlainDateTime(d.year, d.month, d.day, t.hour, t.minute, t.second, t.millisecond, t.microsecond, t.nanosecond, d.calendarId);
            }
            if (item && typeof item === 'object') {
                let d = PlainDate.from(item, opts);
                let t = PlainTime.from(item);
                return new PlainDateTime(d.__isoYear, d.__isoMonth, d.__isoDay, t.hour, t.minute, t.second, t.millisecond, t.microsecond, t.nanosecond, d.__cal);
            }
            throw new TypeError('Invalid PlainDateTime');
        }
        static compare(a, b) {
            let da = PlainDateTime.from(a), db = PlainDateTime.from(b);
            let c = PlainDate.compare(da.__date, db.__date);
            if (c !== 0) return c;
            for (let k of ['hour','minute','second','millisecond','microsecond','nanosecond']) {
                if (da.__time[k] !== db.__time[k]) return da.__time[k] < db.__time[k] ? -1 : 1;
            }
            return 0;
        }
        get calendarId() { return this.__date.calendarId; }
        get era() { return this.__date.era; }
        get eraYear() { return this.__date.eraYear; }
        get year() { return this.__date.year; }
        get month() { return this.__date.month; }
        get monthCode() { return this.__date.monthCode; }
        get day() { return this.__date.day; }
        get dayOfWeek() { return this.__date.dayOfWeek; }
        get dayOfYear() { return this.__date.dayOfYear; }
        get daysInMonth() { return this.__date.daysInMonth; }
        get daysInYear() { return this.__date.daysInYear; }
        get monthsInYear() { return this.__date.monthsInYear; }
        get inLeapYear() { return this.__date.inLeapYear; }
        get hour() { return this.__time.hour; }
        get minute() { return this.__time.minute; }
        get second() { return this.__time.second; }
        get millisecond() { return this.__time.millisecond; }
        get microsecond() { return this.__time.microsecond; }
        get nanosecond() { return this.__time.nanosecond; }
        add(dur, opts) {
            let d = Duration.from(dur);
            let nd = this.__date.add(d, opts);
            return new PlainDateTime(nd.__isoYear, nd.__isoMonth, nd.__isoDay, this.__time.hour, this.__time.minute, this.__time.second, this.__time.millisecond, this.__time.microsecond, this.__time.nanosecond, nd.__cal);
        }
        subtract(dur, opts) { return this.add(Duration.from(dur).negated(), opts); }
        with(fields, opts) {
            let nd = this.__date.with(fields, opts);
            let nt = PlainTime.from({
                hour: fields.hour !== undefined ? fields.hour : this.hour,
                minute: fields.minute !== undefined ? fields.minute : this.minute,
                second: fields.second !== undefined ? fields.second : this.second,
                millisecond: fields.millisecond !== undefined ? fields.millisecond : this.millisecond,
                microsecond: fields.microsecond !== undefined ? fields.microsecond : this.microsecond,
                nanosecond: fields.nanosecond !== undefined ? fields.nanosecond : this.nanosecond
            });
            return new PlainDateTime(nd.__isoYear, nd.__isoMonth, nd.__isoDay, nt.hour, nt.minute, nt.second, nt.millisecond, nt.microsecond, nt.nanosecond, nd.__cal);
        }
        withCalendar(cal) {
            let nd = this.__date.withCalendar(cal);
            return new PlainDateTime(nd.__isoYear, nd.__isoMonth, nd.__isoDay, this.hour, this.minute, this.second, this.millisecond, this.microsecond, this.nanosecond, nd.__cal);
        }
        until(other, opts) { return this.__date.until(PlainDateTime.from(other).__date, opts); }
        since(other, opts) { return PlainDateTime.from(other).__date.until(this.__date, opts); }
        equals(other) {
            let o = PlainDateTime.from(other);
            return PlainDateTime.compare(this, o) === 0 && this.__date.__cal === o.__date.__cal;
        }
        toPlainDate() { return this.__date; }
        toPlainTime() { return this.__time; }
        toZonedDateTime(tz) {
            let ms = Date.UTC(this.__date.__isoYear, this.__date.__isoMonth - 1, this.__date.__isoDay, this.__time.hour, this.__time.minute, this.__time.second, this.__time.millisecond);
            let ns = BigInt(Math.trunc(ms)) * 1000000n + BigInt(this.__time.microsecond) * 1000n + BigInt(this.__time.nanosecond);
            return new ZonedDateTime(ns, typeof tz === 'string' ? tz : (tz && tz.timeZone) || 'UTC', this.__date.__cal);
        }
        toLocaleString(locales, opts) { return this.__date.toLocaleString(locales, opts); }
        toJSON() { return this.toString(); }
        toString(opts) {
            let cn = (opts && opts.calendarName) || 'auto';
            let base = this.__date.toString({ calendarName: 'never' }) + 'T' + this.__time.toString();
            if (cn === 'never' || (cn === 'auto' && this.__date.__cal === 'iso8601')) return base;
            return base + '[u-ca=' + this.__date.__cal + ']';
        }
    }

    class Instant {
        constructor(epochNs) {
            this.__ns = typeof epochNs === 'bigint' ? epochNs : BigInt(epochNs);
        }
        static from(item) {
            if (item instanceof Instant) return new Instant(item.__ns);
            if (typeof item === 'string') {
                let ms = Date.parse(item);
                if (!Number.isFinite(ms)) throw new RangeError('Invalid Instant string: ' + item);
                return new Instant(BigInt(Math.trunc(ms)) * 1000000n);
            }
            throw new TypeError('Invalid Instant');
        }
        static fromEpochMilliseconds(ms) { return new Instant(BigInt(Math.trunc(ms)) * 1000000n); }
        static fromEpochNanoseconds(ns) { return new Instant(BigInt(ns)); }
        get epochNanoseconds() { return this.__ns; }
        get epochMilliseconds() { return Number(this.__ns / 1000000n); }
        toZonedDateTimeISO(tz) { return new ZonedDateTime(this.__ns, '' + (tz || 'UTC'), 'iso8601'); }
        toString() { return new Date(this.epochMilliseconds).toISOString(); }
    }

    class ZonedDateTime {
        constructor(epochNs, timeZone = 'UTC', calendar = 'iso8601') {
            this.__ns = typeof epochNs === 'bigint' ? epochNs : BigInt(epochNs);
            this.timeZoneId = '' + timeZone;
            this.__cal = __aeroTemporalCalCanon('' + calendar);
        }
        static from(item, opts) {
            if (item instanceof ZonedDateTime) return new ZonedDateTime(item.__ns, item.timeZoneId, item.__cal);
            if (typeof item === 'string') {
                let br = item.indexOf('[');
                let tz = 'UTC';
                let cal = 'iso8601';
                let rest = item;
                while (rest.indexOf('[') >= 0) {
                    let s = rest.indexOf('['), e = rest.indexOf(']', s);
                    if (e < 0) break;
                    let tag = rest.slice(s + 1, e);
                    if (tag.startsWith('u-ca=')) cal = tag.slice(5);
                    else tz = tag;
                    rest = rest.slice(0, s) + rest.slice(e + 1);
                }
                let isoPart = rest;
                let ms = Date.parse(isoPart);
                if (!Number.isFinite(ms)) {
                    let d = parseIsoDateStr(isoPart);
                    let t = isoPart.indexOf('T') >= 0 ? parseIsoTimeStr(isoPart) : { hour: 0, minute: 0, second: 0, millisecond: 0, microsecond: 0, nanosecond: 0 };
                    ms = Date.UTC(d.year, d.month - 1, d.day, t.hour, t.minute, t.second, t.millisecond);
                }
                if (!Number.isFinite(ms)) throw new RangeError('Invalid ZonedDateTime: ' + item);
                return new ZonedDateTime(BigInt(Math.trunc(ms)) * 1000000n, tz, cal);
            }
            if (item && typeof item === 'object') {
                let tz = item.timeZone ? '' + item.timeZone : 'UTC';
                let d = PlainDate.from(item, opts);
                let t = PlainTime.from(item);
                let ms = Date.UTC(d.__isoYear, d.__isoMonth - 1, d.__isoDay, t.hour, t.minute, t.second, t.millisecond);
                let ns = BigInt(Math.trunc(ms)) * 1000000n + BigInt(t.microsecond) * 1000n + BigInt(t.nanosecond);
                return new ZonedDateTime(ns, tz, d.__cal);
            }
            throw new TypeError('Invalid ZonedDateTime');
        }
        static compare(a, b) {
            let za = ZonedDateTime.from(a), zb = ZonedDateTime.from(b);
            if (za.__ns < zb.__ns) return -1;
            if (za.__ns > zb.__ns) return 1;
            return 0;
        }
        get epochNanoseconds() { return this.__ns; }
        get epochMilliseconds() { return Number(this.__ns / 1000000n); }
        get calendarId() { return this.__cal; }
        get era() { return this.toPlainDate().era; }
        get eraYear() { return this.toPlainDate().eraYear; }
        get year() { return this.toPlainDate().year; }
        get month() { return this.toPlainDate().month; }
        get monthCode() { return this.toPlainDate().monthCode; }
        get day() { return this.toPlainDate().day; }
        get dayOfWeek() { return this.toPlainDate().dayOfWeek; }
        get dayOfYear() { return this.toPlainDate().dayOfYear; }
        get daysInMonth() { return this.toPlainDate().daysInMonth; }
        get daysInYear() { return this.toPlainDate().daysInYear; }
        get monthsInYear() { return this.toPlainDate().monthsInYear; }
        get inLeapYear() { return this.toPlainDate().inLeapYear; }
        get hour() { return new Date(this.epochMilliseconds).getUTCHours(); }
        get minute() { return new Date(this.epochMilliseconds).getUTCMinutes(); }
        get second() { return new Date(this.epochMilliseconds).getUTCSeconds(); }
        get millisecond() { return new Date(this.epochMilliseconds).getUTCMilliseconds(); }
        get microsecond() { return Number((this.__ns / 1000n) % 1000n); }
        get nanosecond() { return Number(this.__ns % 1000n); }
        add(dur, opts) {
            let d = Duration.from(dur);
            let nd = this.toPlainDate().add(d, opts);
            let extraMs = ((d.hours * 3600 + d.minutes * 60 + d.seconds) * 1000 + d.milliseconds);
            let ms = Date.UTC(nd.__isoYear, nd.__isoMonth - 1, nd.__isoDay, this.hour, this.minute, this.second, this.millisecond) + extraMs;
            let ns = BigInt(Math.trunc(ms)) * 1000000n + BigInt(this.microsecond + d.microseconds) * 1000n + BigInt(this.nanosecond + d.nanoseconds);
            return new ZonedDateTime(ns, this.timeZoneId, this.__cal);
        }
        subtract(dur, opts) { return this.add(Duration.from(dur).negated(), opts); }
        with(fields, opts) {
            let nd = this.toPlainDate().with(fields, opts);
            let nt = PlainTime.from({
                hour: fields.hour !== undefined ? fields.hour : this.hour,
                minute: fields.minute !== undefined ? fields.minute : this.minute,
                second: fields.second !== undefined ? fields.second : this.second,
                millisecond: fields.millisecond !== undefined ? fields.millisecond : this.millisecond,
                microsecond: fields.microsecond !== undefined ? fields.microsecond : this.microsecond,
                nanosecond: fields.nanosecond !== undefined ? fields.nanosecond : this.nanosecond
            });
            let ms = Date.UTC(nd.__isoYear, nd.__isoMonth - 1, nd.__isoDay, nt.hour, nt.minute, nt.second, nt.millisecond);
            let ns = BigInt(Math.trunc(ms)) * 1000000n + BigInt(nt.microsecond) * 1000n + BigInt(nt.nanosecond);
            return new ZonedDateTime(ns, this.timeZoneId, nd.__cal);
        }
        withCalendar(cal) { return new ZonedDateTime(this.__ns, this.timeZoneId, cal); }
        until(other, opts) { return this.toPlainDateTime().until(ZonedDateTime.from(other).toPlainDateTime(), opts); }
        since(other, opts) { return ZonedDateTime.from(other).toPlainDateTime().until(this.toPlainDateTime(), opts); }
        round(opts) {
            let unit = typeof opts === 'string' ? opts : (opts && opts.smallestUnit) || 'nanosecond';
            let factor = 1n;
            if (unit === 'microsecond' || unit === 'microseconds') factor = 1000n;
            else if (unit === 'millisecond' || unit === 'milliseconds') factor = 1000000n;
            else if (unit === 'second' || unit === 'seconds') factor = 1000000000n;
            else if (unit === 'minute' || unit === 'minutes') factor = 60000000000n;
            else if (unit === 'hour' || unit === 'hours') factor = 3600000000000n;
            else if (unit === 'day' || unit === 'days') factor = 86400000000000n;
            let rem = this.__ns % factor;
            let rounded = this.__ns - rem + (rem * 2n >= factor ? factor : 0n);
            return new ZonedDateTime(rounded, this.timeZoneId, this.__cal);
        }
        equals(other) {
            let o = ZonedDateTime.from(other);
            return this.__ns === o.__ns && this.timeZoneId === o.timeZoneId && this.__cal === o.__cal;
        }
        toInstant() { return new Instant(this.__ns); }
        toPlainDate() {
            let dt = new Date(this.epochMilliseconds);
            return new PlainDate(dt.getUTCFullYear(), dt.getUTCMonth() + 1, dt.getUTCDate(), this.__cal);
        }
        toPlainTime() { return new PlainTime(this.hour, this.minute, this.second, this.millisecond, this.microsecond, this.nanosecond); }
        toPlainDateTime() {
            let dt = new Date(this.epochMilliseconds);
            return new PlainDateTime(dt.getUTCFullYear(), dt.getUTCMonth() + 1, dt.getUTCDate(), this.hour, this.minute, this.second, this.millisecond, this.microsecond, this.nanosecond, this.__cal);
        }
        startOfDay() {
            let pd = this.toPlainDate();
            let ms = Date.UTC(pd.__isoYear, pd.__isoMonth - 1, pd.__isoDay, 0, 0, 0, 0);
            return new ZonedDateTime(BigInt(Math.trunc(ms)) * 1000000n, this.timeZoneId, this.__cal);
        }
        toLocaleString(locales, opts) { return this.toPlainDateTime().toLocaleString(locales, opts); }
        toJSON() { return this.toString(); }
        toString(opts) {
            let cn = (opts && opts.calendarName) || 'auto';
            let base = this.toInstant().toString().replace('Z', '+00:00') + '[' + this.timeZoneId + ']';
            if (cn === 'never' || (cn === 'auto' && this.__cal === 'iso8601')) return base;
            return base + '[u-ca=' + this.__cal + ']';
        }
    }

    class PlainYearMonth {
        constructor(y, m, cal = 'iso8601', refDay = 1) { this.__d = new PlainDate(y, m, refDay, cal); }
        static from(item, opts) {
            if (item instanceof PlainYearMonth) return new PlainYearMonth(item.__d.__isoYear, item.__d.__isoMonth, item.__d.__cal, item.__d.__isoDay);
            let d = PlainDate.from(typeof item === 'object' && item !== null ? Object.assign({ day: 1 }, item) : item, opts);
            return new PlainYearMonth(d.__isoYear, d.__isoMonth, d.__cal, d.__isoDay);
        }
        static compare(a, b) {
            let ya = PlainYearMonth.from(a), yb = PlainYearMonth.from(b);
            return PlainDate.compare(ya.__d, yb.__d);
        }
        get era() { return this.__d.era; }
        get eraYear() { return this.__d.eraYear; }
        get year() { return this.__d.year; }
        get month() { return this.__d.month; }
        get monthCode() { return this.__d.monthCode; }
        get calendarId() { return this.__d.calendarId; }
        get daysInMonth() { return this.__d.daysInMonth; }
        get daysInYear() { return this.__d.daysInYear; }
        get monthsInYear() { return this.__d.monthsInYear; }
        get inLeapYear() { return this.__d.inLeapYear; }
        add(dur, opts) {
            let nd = this.__d.add(dur, opts);
            return new PlainYearMonth(nd.__isoYear, nd.__isoMonth, nd.__cal, nd.__isoDay);
        }
        subtract(dur, opts) {
            let nd = this.__d.subtract(dur, opts);
            return new PlainYearMonth(nd.__isoYear, nd.__isoMonth, nd.__cal, nd.__isoDay);
        }
        with(fields, opts) {
            let nd = this.__d.with(fields, opts);
            return new PlainYearMonth(nd.__isoYear, nd.__isoMonth, nd.__cal, nd.__isoDay);
        }
        until(other, opts) { return this.__d.until(PlainYearMonth.from(other).__d, opts); }
        since(other, opts) { return PlainYearMonth.from(other).__d.until(this.__d, opts); }
        equals(other) {
            let o = PlainYearMonth.from(other);
            return this.__d.equals(o.__d);
        }
        toPlainDate(item) {
            return this.__d.with({ day: item && item.day !== undefined ? item.day : 1 });
        }
        toLocaleString(locales, opts) { return this.__d.toLocaleString(locales, opts); }
        toJSON() { return this.toString(); }
        toString(opts) {
            let cn = (opts && opts.calendarName) || 'auto';
            let base = pad4(this.__d.__isoYear) + '-' + pad2(this.__d.__isoMonth);
            if (cn === 'never' || (cn === 'auto' && this.__d.__cal === 'iso8601')) return base;
            return base + '-' + pad2(this.__d.__isoDay) + '[u-ca=' + this.__d.__cal + ']';
        }
    }

    class PlainMonthDay {
        constructor(m, d, cal = 'iso8601') { this.__d = new PlainDate(1972, m, d, cal); }
        static from(item, opts) { let d = PlainDate.from(typeof item === 'object' ? Object.assign({ year: 1972 }, item) : item, opts); return new PlainMonthDay(d.__isoMonth, d.__isoDay, d.__cal); }
        get monthCode() { return this.__d.monthCode; }
        get day() { return this.__d.day; }
        get calendarId() { return this.__d.calendarId; }
        toString() { return pad2(this.__d.__isoMonth) + '-' + pad2(this.__d.__isoDay); }
    }

    const Now = {
        timeZoneId() { return 'UTC'; },
        instant() { return Instant.fromEpochMilliseconds(Math.trunc(Date.now())); },
        zonedDateTimeISO(tz) { return new ZonedDateTime(BigInt(Math.trunc(Date.now())) * 1000000n, tz || 'UTC', 'iso8601'); },
        plainDateTimeISO(tz) {
            let dt = new Date();
            return new PlainDateTime(dt.getUTCFullYear(), dt.getUTCMonth() + 1, dt.getUTCDate(), dt.getUTCHours(), dt.getUTCMinutes(), dt.getUTCSeconds(), dt.getUTCMilliseconds());
        },
        plainDateISO(tz) {
            let dt = new Date();
            return new PlainDate(dt.getUTCFullYear(), dt.getUTCMonth() + 1, dt.getUTCDate(), 'iso8601');
        },
        plainTimeISO(tz) {
            let dt = new Date();
            return new PlainTime(dt.getUTCHours(), dt.getUTCMinutes(), dt.getUTCSeconds(), dt.getUTCMilliseconds());
        }
    };

    global.Temporal = {
        Now,
        Instant,
        PlainDate,
        PlainTime,
        PlainDateTime,
        ZonedDateTime,
        Duration,
        PlainYearMonth,
        PlainMonthDay
    };
})(globalThis);
"#;
