use http::header::{CONTENT_LENGTH, CONTENT_TYPE, ETAG, IntoHeaderName, InvalidHeaderValue};
use http::{HeaderMap, HeaderValue, Response, StatusCode};
use regex::regex;
use serde::Serialize;
use snafu::ResultExt;
use std::str::FromStr;

#[derive(Debug, snafu::Snafu)]
pub(crate) enum ApiResponseError {
    SerializeError { source: serde_json::Error },
    InvalidPart { source: http::Error },
    InvalidHeaderValue { source: http::header::InvalidHeaderValue },
}

pub(crate) trait HeaderModify {
    fn modify(self, headers: &mut HeaderMap<HeaderValue>) -> Result<(), InvalidHeaderValue>;
}

impl<K, V, const N: usize> HeaderModify for [(K, V); N]
where
    K: IntoHeaderName,
    V: TryInto<HeaderValue, Error = InvalidHeaderValue>,
{
    fn modify(self, headers: &mut HeaderMap<HeaderValue>) -> Result<(), InvalidHeaderValue> {
        for (k, v) in self {
            headers.append(k, v.try_into()?);
        }
        Ok(())
    }
}

pub(crate) struct SetHeader<K, V>(pub K, pub V);

impl<K, V> HeaderModify for SetHeader<K, V>
where
    K: IntoHeaderName,
    V: TryInto<HeaderValue, Error = InvalidHeaderValue>,
{
    fn modify(self, headers: &mut HeaderMap<HeaderValue>) -> Result<(), InvalidHeaderValue> {
        headers.insert(self.0, self.1.try_into()?);
        Ok(())
    }
}

pub(crate) trait IntoResponse {
    fn into_response(self) -> Result<Response<Vec<u8>>, ApiResponseError>;
}

pub struct Json<T>(pub T);

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Result<Response<Vec<u8>>, ApiResponseError> {
        let body = serde_json_canonicalizer::to_vec(&self.0).context(SerializeSnafu)?;
        Response::builder()
            .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
            .header(CONTENT_LENGTH, HeaderValue::from(body.len()))
            .body(body)
            .context(InvalidPartSnafu)
    }
}

impl IntoResponse for StatusCode {
    fn into_response(self) -> Result<Response<Vec<u8>>, ApiResponseError> {
        Response::builder()
            .status(self)
            .header(CONTENT_LENGTH, HeaderValue::from(0))
            .body(vec![])
            .context(InvalidPartSnafu)
    }
}

impl<T: IntoResponse> IntoResponse for (StatusCode, T) {
    fn into_response(self) -> Result<Response<Vec<u8>>, ApiResponseError> {
        let mut response = self.1.into_response()?;
        *response.status_mut() = self.0;
        Ok(response)
    }
}

impl<HM: HeaderModify, T: IntoResponse> IntoResponse for (HM, T) {
    fn into_response(self) -> Result<Response<Vec<u8>>, ApiResponseError>
    where
        Self: Sized,
    {
        let mut response = self.1.into_response()?;
        self.0.modify(response.headers_mut()).context(InvalidHeaderValueSnafu)?;
        Ok(response)
    }
}

impl<HM: HeaderModify, T: IntoResponse> IntoResponse for (StatusCode, HM, T) {
    fn into_response(self) -> Result<Response<Vec<u8>>, ApiResponseError>
    where
        Self: Sized,
    {
        let mut response = self.2.into_response()?;
        *response.status_mut() = self.0;
        self.1.modify(response.headers_mut()).context(InvalidHeaderValueSnafu)?;
        Ok(response)
    }
}

pub(crate) enum ETag<T: AsRef<str>> {
    Storage(T),
    Weak(T),
}

impl<T: AsRef<str>> ETag<T> {
    pub(crate) fn inner(&self) -> &T {
        match self {
            ETag::Storage(v) => v,
            ETag::Weak(v) => v,
        }
    }
    pub(crate) fn into_inner(self) -> T {
        match self {
            ETag::Storage(v) => v,
            ETag::Weak(v) => v,
        }
    }
}

impl FromStr for ETag<String> {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match regex!(r#"^(W/)?"(\w+)"$"#).captures(s) {
            Some(cap) => {
                let (_, [weak, revision]) = cap.extract();
                Ok(if weak == "" {
                    ETag::Storage(revision.to_string())
                } else {
                    ETag::Weak(revision.to_string())
                })
            }
            None => Err(()),
        }
    }
}

impl<T: AsRef<str>> HeaderModify for ETag<T> {
    fn modify(self, headers: &mut HeaderMap<HeaderValue>) -> Result<(), InvalidHeaderValue> {
        match self {
            ETag::Storage(v) => headers.insert(ETAG, format!("\"{}\"", v.as_ref()).try_into()?),
            ETag::Weak(v) => headers.insert(ETAG, format!("W/\"{}\"", v.as_ref()).try_into()?),
        };
        Ok(())
    }
}

macro_rules! impl_into_response_by_json {
    ($typ:ty) => {
        impl $crate::api::helpers::IntoResponse for $typ {
            fn into_response(
                self,
            ) -> Result<::http::Response<::std::vec::Vec<u8>>, $crate::api::helpers::ApiResponseError> {
                Json(self).into_response()
            }
        }
    };
}

use crate::api::ApiError;
pub(crate) use impl_into_response_by_json;

impl IntoResponse for ApiError {
    fn into_response(self) -> Result<Response<Vec<u8>>, ApiResponseError> {
        Ok(match self {
            ApiError::InvalidInput(_) => Response::builder().status(400).body(vec![]).unwrap(),
            ApiError::RevisionConflict { .. } => Response::builder().status(400).body(vec![]).unwrap(),
            ApiError::NotFound => Response::builder().status(404).body(vec![]).unwrap(),
            ApiError::Internal => Response::builder().status(500).body(vec![]).unwrap(),
        })
    }
}
