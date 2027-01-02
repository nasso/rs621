use crate::error::Error;

use {
    super::{
        client::{Client, Cursor, QueryFuture},
        error::Result as Rs621Result,
    },
    chrono::{offset::Utc, DateTime},
    derivative::Derivative,
    futures::{
        prelude::*,
        task::{Context, Poll},
    },
    itertools::Itertools,
    serde::{
        de::{self, Error as _, Visitor},
        Deserialize, Deserializer, Serialize,
    },
    std::{borrow::Borrow, pin::Pin},
};

/// Chunk size used for iterators performing requests
const ITER_CHUNK_SIZE: u64 = 320;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Files {
    pub meta: FilesMeta,
    pub original: FilesOriginal,
    pub preview: FilesSample,
    pub sample: FilesSample,

    #[serde(default)]
    pub video: Option<FilesVideo>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FilesMeta {
    pub md5: String,
    pub ext: String,
    pub size: u64,
    pub duration: Option<f64>,
    pub has_sample: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FilesOriginal {
    pub width: u64,
    pub height: u64,
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FilesSample {
    pub width: u64,
    pub height: u64,
    pub jpg: Option<String>,
    pub webp: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FilesVideo {
    pub has: bool,
    pub original: SampleAlternate,
    pub variants: VideoVariants,
    pub samples: VideoSamples,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SampleAlternate {
    pub fps: f64,
    pub codec: Option<String>,
    pub size: u64,
    pub width: u64,
    pub height: u64,
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VideoVariants {
    #[serde(default)]
    pub webm: Option<SampleAlternate>,

    #[serde(default)]
    pub mp4: Option<SampleAlternate>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VideoSamples {
    #[serde(default, rename = "480p")]
    pub p480: Option<SampleAlternate>,

    #[serde(default, rename = "720p")]
    pub p720: Option<SampleAlternate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Score {
    pub up: i64,
    pub down: i64,
    pub total: i64,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Clone)]
pub struct UpDownVote {
    pub up: i64,
    pub down: i64,
    pub score: i64,

    #[serde(deserialize_with = "VoteDir::deserialize_our_score")]
    pub our_score: Option<VoteDir>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Stats {
    pub score: Score,
    pub fav_count: u64,
    pub is_favorited: bool,
    #[serde(deserialize_with = "VoteDir::deserialize_our_score")]
    pub vote: Option<VoteDir>,
    pub comment_count: u64,
    pub hotness: f64,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum VoteMethod {
    Toggle,
    Set,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum VoteDir {
    Up,
    Down,
}

impl VoteDir {
    fn deserialize_our_score<'de, D>(d: D) -> Result<Option<VoteDir>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let result = match i8::deserialize(d)? {
            -1 => Some(VoteDir::Down),
            0 => None,
            1 => Some(VoteDir::Up),

            other => {
                return Err(D::Error::invalid_value(
                    de::Unexpected::Signed(other.into()),
                    &"-1, 0, 1",
                ))
            }
        };

        Ok(result)
    }
}

impl From<VoteDir> for i8 {
    fn from(value: VoteDir) -> Self {
        match value {
            VoteDir::Up => 1,
            VoteDir::Down => -1,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Deserialize, Clone)]
pub struct PostFlags {
    #[serde(deserialize_with = "nullable_bool_from_json")]
    pub pending: bool,
    #[serde(deserialize_with = "nullable_bool_from_json")]
    pub flagged: bool,
    #[serde(deserialize_with = "nullable_bool_from_json")]
    pub note_locked: bool,
    #[serde(deserialize_with = "nullable_bool_from_json")]
    pub status_locked: bool,
    #[serde(deserialize_with = "nullable_bool_from_json")]
    pub rating_locked: bool,
    #[serde(deserialize_with = "nullable_bool_from_json")]
    pub deleted: bool,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Clone, Copy)]
pub enum PostRating {
    #[serde(rename = "s")]
    Safe,
    #[serde(rename = "q")]
    Questionable,
    #[serde(rename = "e")]
    Explicit,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Clone)]
pub struct PostRelationships {
    pub parent_id: Option<u64>,
    pub children: Vec<u64>,
}

/// Structure representing a post.
#[derive(Debug, PartialEq, Deserialize, Clone)]
pub struct Post {
    pub id: u64,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
    pub files: Files,
    pub stats: Stats,
    pub tags: Vec<String>,
    pub locked_tags: Vec<String>,
    pub change_seq: u64,
    pub flags: PostFlags,
    pub rating: PostRating,
    pub sources: Vec<String>,
    pub pools: Vec<u64>,
    pub relationships: PostRelationships,
    pub approver_id: Option<u64>,
    pub uploader_id: u64,
    pub uploader_name: String,
    pub description: String,
    pub has: Has,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Clone)]
pub struct Has {
    pub parent: bool,
    pub children: bool,
    pub active_children: bool,
    pub notes: bool,
    pub sample: bool,
}

#[derive(Debug, PartialEq, Eq, Deserialize, Clone)]
#[non_exhaustive]
pub struct PostFavorite {
    pub post_id: u64,
    pub favorite_count: u64,
}

fn nullable_bool_from_json<'de, D>(de: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    struct NullableBoolVisitor;

    impl<'de> Visitor<'de> for NullableBoolVisitor {
        type Value = bool;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("null or bool")
        }

        fn visit_bool<E: de::Error>(self, v: bool) -> Result<bool, E> {
            Ok(v)
        }

        fn visit_unit<E: de::Error>(self) -> Result<bool, E> {
            Ok(false)
        }
    }

    de.deserialize_any(NullableBoolVisitor)
}

/// A search query. Contains information about the tags used and an URL encoded version of the tags.
#[derive(Debug, PartialEq, Clone)]
pub struct Query {
    url_encoded_tags: String,
    ordered: bool,
}

impl<T> From<&[T]> for Query
where
    T: AsRef<str>,
{
    fn from(q: &[T]) -> Self {
        let tags: Vec<&str> = q.iter().map(|t| t.as_ref()).collect();
        let query_str = tags.join(" ");
        let url_encoded_tags = urlencoding::encode(&query_str);
        let ordered = tags.iter().any(|t| t.starts_with("order:"));

        Query {
            url_encoded_tags: url_encoded_tags.into_owned(),
            ordered,
        }
    }
}

/// Iterator returning posts from a search query.
#[derive(Derivative)]
#[derivative(Debug)]
pub struct PostSearchStream<'a> {
    client: &'a Client,
    query: Query,

    query_url: Option<String>,

    #[derivative(Debug = "ignore")]
    query_future: Option<Pin<QueryFuture>>,

    next_page: Cursor,
    chunk: Vec<Rs621Result<Post>>,
    ended: bool,
}

impl<'a> PostSearchStream<'a> {
    fn new<T: Into<Query>>(client: &'a Client, query: T, page: Cursor) -> Self {
        PostSearchStream {
            client,
            query: query.into(),

            query_url: None,
            query_future: None,

            next_page: page,
            chunk: Vec::new(),
            ended: false,
        }
    }
}

impl<'a> Stream for PostSearchStream<'a> {
    type Item = Rs621Result<Post>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Rs621Result<Post>>> {
        enum QueryPollRes {
            Pending,
            Err(crate::error::Error),
            NotFetching,
        }

        let this = self.get_mut();

        loop {
            // poll the pending query future if there's any
            let query_status = if let Some(ref mut fut) = this.query_future {
                match fut.as_mut().poll(cx) {
                    Poll::Ready(res) => {
                        // the future is finished, drop it
                        this.query_future = None;

                        match res {
                            Ok(body) => {
                                // put everything in the chunk
                                this.chunk =
                                    match serde_json::from_value::<Vec<Post>>(body) {
                                        Ok(res) => res
                                            .into_iter()
                                            .rev()
                                            .map(Ok)
                                            .collect(),
                                        Err(e) => vec![Err(e.into())],
                                    };

                                let last_id = match this.chunk.first() {
                                    Some(Ok(post)) => post.id,
                                    _ => 0,
                                };

                                // we now know what will be the next page
                                this.next_page = if this.query.ordered {
                                    match this.next_page {
                                        Cursor::Page(i) => Cursor::Page(i + 1),
                                        _ => Cursor::Page(1),
                                    }
                                } else {
                                    match this.next_page {
                                        Cursor::Page(_) => Cursor::Before(last_id),
                                        Cursor::Before(_) => Cursor::Before(last_id),
                                        Cursor::After(_) => Cursor::After(last_id),
                                    }
                                };

                                // mark the stream as ended if there was no posts
                                this.ended = this.chunk.is_empty();
                                QueryPollRes::NotFetching
                            }

                            // if there was an error, stream it and mark the stream as ended
                            Err(e) => {
                                this.ended = true;
                                QueryPollRes::Err(e)
                            }
                        }
                    }

                    Poll::Pending => QueryPollRes::Pending,
                }
            } else {
                QueryPollRes::NotFetching
            };

            match query_status {
                QueryPollRes::Err(e) => return Poll::Ready(Some(Err(e))),
                QueryPollRes::Pending => return Poll::Pending,
                QueryPollRes::NotFetching if this.ended => {
                    // the stream ended because:
                    // 1. there was an error
                    // 2. there's simply no more elements
                    return Poll::Ready(None);
                }
                QueryPollRes::NotFetching if !this.chunk.is_empty() => {
                    // get a post
                    let post = this.chunk.pop().unwrap();

                    // stream the post
                    return Poll::Ready(Some(post));
                }
                QueryPollRes::NotFetching => {
                    // we need to load a new chunk of posts
                    let url = format!(
                        "/posts.json?limit={}&page={}&tags={}",
                        ITER_CHUNK_SIZE,
                        match this.next_page {
                            Cursor::Page(i) => format!("{i}"),
                            Cursor::Before(i) => format!("b{i}"),
                            Cursor::After(i) => format!("a{i}"),
                        },
                        this.query.url_encoded_tags
                    );
                    this.query_url = Some(url);

                    // get the JSON
                    this.query_future = Some(Box::pin(
                        this.client
                            .get_json_endpoint(this.query_url.as_ref().unwrap()),
                    ));
                }
            }
        }
    }
}

/// Iterator returning posts from a search query.
#[derive(Derivative)]
#[derivative(Debug)]
pub struct PostStream<'a, I, T>
where
    T: Borrow<u64> + Unpin,
    I: Iterator<Item = T> + Unpin,
{
    client: &'a Client,
    ids: I,

    query_url: Option<String>,

    #[derivative(Debug = "ignore")]
    query_future: Option<Pin<QueryFuture>>,

    chunk: Vec<Rs621Result<Post>>,
}

impl<'a, I, T> PostStream<'a, I, T>
where
    T: Borrow<u64> + Unpin,
    I: Iterator<Item = T> + Unpin,
{
    fn new(client: &'a Client, ids: I) -> Self {
        PostStream {
            client,
            ids,
            query_url: None,
            query_future: None,
            chunk: Vec::new(),
        }
    }
}

impl<'a, I, T> Stream for PostStream<'a, I, T>
where
    T: Borrow<u64> + Unpin,
    I: Iterator<Item = T> + Unpin,
{
    type Item = Rs621Result<Post>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Rs621Result<Post>>> {
        enum QueryPollRes {
            Pending,
            Err(crate::error::Error),
            NotFetching,
        }

        let this = self.get_mut();

        loop {
            // poll the pending query future if there's any
            let query_status = if let Some(ref mut fut) = this.query_future {
                match fut.as_mut().poll(cx) {
                    Poll::Ready(res) => {
                        // the future is finished, drop it
                        this.query_future = None;

                        match res {
                            Ok(body) => {
                                // put everything in the chunk
                                this.chunk =
                                    match serde_json::from_value::<Vec<Post>>(body) {
                                        Ok(res) => res
                                            .into_iter()
                                            .rev()
                                            .map(Ok)
                                            .collect(),
                                        Err(e) => vec![Err(e.into())],
                                    };

                                QueryPollRes::NotFetching
                            }

                            // if there was an error, stream it
                            Err(e) => QueryPollRes::Err(e),
                        }
                    }

                    Poll::Pending => QueryPollRes::Pending,
                }
            } else {
                QueryPollRes::NotFetching
            };

            match query_status {
                QueryPollRes::Err(e) => return Poll::Ready(Some(Err(e))),
                QueryPollRes::Pending => return Poll::Pending,
                QueryPollRes::NotFetching if !this.chunk.is_empty() => {
                    // get a post
                    let post = this.chunk.pop().unwrap();

                    // stream the post
                    return Poll::Ready(Some(post));
                }
                QueryPollRes::NotFetching => {
                    // we need to load a new chunk of posts
                    let id_list = this.ids.by_ref().take(100).map(|x| *x.borrow()).join(",");

                    if id_list.is_empty() {
                        // the stream ended
                        return Poll::Ready(None);
                    }

                    let url = format!("/posts.json?tags=id%3A{}", id_list);
                    this.query_url = Some(url);

                    // get the JSON
                    this.query_future = Some(Box::pin(
                        this.client
                            .get_json_endpoint(this.query_url.as_ref().unwrap()),
                    ));
                }
            }
        }
    }
}

impl Client {
    /// Returns posts with the given IDs. Note that the order is NOT preserved!
    ///
    /// ```no_run
    /// # use rs621::client::Client;
    /// use futures::prelude::*;
    ///
    /// # #[tokio::main]
    /// # async fn main() -> rs621::error::Result<()> {
    /// let client = Client::new("https://e926.net", "MyProject/1.0 (by username on e621)")?;
    /// let mut post_stream = client.get_posts(&[8595, 535, 2105, 1470]);
    ///
    /// while let Some(post) = post_stream.next().await {
    ///     println!("Post #{}", post?.id);
    /// }
    /// # Ok(()) }
    /// ```
    pub fn get_posts<'a, I, J, T>(&'a self, ids: I) -> PostStream<'a, J, T>
    where
        T: Borrow<u64> + Unpin,
        J: Iterator<Item = T> + Unpin,
        I: IntoIterator<Item = T, IntoIter = J> + Unpin,
    {
        PostStream::new(self, ids.into_iter())
    }

    /// Returns a Stream over all the posts matching the search query.
    ///
    /// ```no_run
    /// # use rs621::{client::Client, post::PostRating};
    /// use futures::prelude::*;
    ///
    /// # #[tokio::main]
    /// # async fn main() -> rs621::error::Result<()> {
    /// let client = Client::new("https://e926.net", "MyProject/1.0 (by username on e621)")?;
    ///
    /// let mut post_stream = client.post_search(&["fluffy", "rating:s"][..]).take(3);
    ///
    /// while let Some(post) = post_stream.next().await {
    ///     assert_eq!(post?.rating, PostRating::Safe);
    /// }
    /// # Ok(()) }
    /// ```
    pub fn post_search<'a, T: Into<Query>>(&'a self, tags: T) -> PostSearchStream<'a> {
        self.post_search_from_page(tags, Cursor::Page(1))
    }

    /// Returns a Stream over all the posts matching the search query, starting from the given page.
    ///
    /// ```no_run
    /// # use {
    /// #     rs621::{client::Client, post::PostRating},
    /// #     futures::prelude::*,
    /// # };
    /// use rs621::client::Cursor;
    /// # #[tokio::main]
    /// # async fn main() -> rs621::error::Result<()> {
    /// let client = Client::new("https://e926.net", "MyProject/1.0 (by username on e621)")?;
    ///
    /// let mut post_stream = client
    ///     .post_search_from_page(&["fluffy", "rating:s"][..], Cursor::Before(123456))
    ///     .take(3);
    ///
    /// while let Some(post) = post_stream.next().await {
    ///     let post = post?;
    ///     assert!(post.id < 123456);
    ///     assert_eq!(post.rating, PostRating::Safe);
    /// }
    /// # Ok(()) }
    /// ```
    pub fn post_search_from_page<'a, T: Into<Query>>(
        &'a self,
        tags: T,
        page: Cursor,
    ) -> PostSearchStream<'a> {
        PostSearchStream::new(self, tags, page)
    }

    /// Mark a [`Post`] (identified by `id`) as particularly liked.
    ///
    /// ```no_run
    /// # use {
    /// #     rs621::client::Client,
    /// #     futures::prelude::*,
    /// # };
    /// # #[tokio::main]
    /// # async fn main() -> rs621::error::Result<()> {
    /// let client = Client::new("https://e926.net", "MyProject/1.0 (by username on e621)")?;
    ///
    /// let response = client.post_favorite(1234).await?;
    /// assert_eq!(response.post_id, 1234);
    /// # Ok(()) }
    /// ```
    pub async fn post_favorite(&self, id: u64) -> Result<PostFavorite, Error> {
        #[derive(Serialize)]
        struct Form {
            post_id: u64,
        }

        let response = self
            .post_form("/favorites.json", &Form { post_id: id })
            .await?;

        Ok(serde_json::from_value(response)?)
    }

    /// Mark a [`Post`] (identified by `id`) as no longer particularly liked.
    ///
    /// ```no_run
    /// # use {
    /// #     rs621::client::Client,
    /// #     futures::prelude::*,
    /// # };
    /// # #[tokio::main]
    /// # async fn main() -> rs621::error::Result<()> {
    /// let client = Client::new("https://e926.net", "MyProject/1.0 (by username on e621)")?;
    ///
    /// client.post_unfavorite(1234).await?;
    /// # Ok(()) }
    /// ```
    pub async fn post_unfavorite(&self, id: u64) -> Result<(), Error> {
        self.delete(&format!("/favorites/{id}.json")).await?;
        Ok(())
    }

    /// Vote a [`Post`] (identified by `id`) up or down.
    ///
    /// Use [`VoteDir::Toggle`] to clear an existing vote.
    ///
    /// ```no_run
    /// # use {
    /// #     rs621::client::Client,
    /// #     rs621::post::{VoteDir, VoteMethod},
    /// #     futures::prelude::*,
    /// # };
    /// # #[tokio::main]
    /// # async fn main() -> rs621::error::Result<()> {
    /// let client = Client::new("https://e926.net", "MyProject/1.0 (by username on e621)")?;
    ///
    /// let scores = client.post_vote(1234, VoteMethod::Set, VoteDir::Up).await?;
    /// assert_eq!(scores.our_score, Some(VoteDir::Up));
    /// # Ok(()) }
    /// ```
    pub async fn post_vote(
        &self,
        id: u64,
        method: VoteMethod,
        dir: VoteDir,
    ) -> Result<UpDownVote, Error> {
        #[derive(Serialize)]
        struct Form {
            score: i8,

            #[serde(skip_serializing_if = "is_false")]
            no_unvote: bool,
        }

        let response = self
            .post_form(
                &format!("/posts/{id}/votes.json"),
                &Form {
                    score: i8::from(dir),
                    no_unvote: method == VoteMethod::Set,
                },
            )
            .await?;

        Ok(serde_json::from_value(response)?)
    }
}

fn is_false(b: &bool) -> bool {
    !b
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockito::{mock, Matcher};

    #[tokio::test]
    async fn post_vote_up_set() {
        let mut client = Client::new(&mockito::server_url(), b"rs621/unit_test").unwrap();
        client.login("foo".into(), "bar".into());

        let body = r#"{"score":41,"up":44,"down":-3,"our_score":1}"#;

        let _m = mock(
            "POST",
            Matcher::Exact("/posts/1234/votes.json?login=foo&api_key=bar".into()),
        )
        .match_body("score=1&no_unvote=true")
        .with_body(body)
        .create();

        let expected = serde_json::from_str::<UpDownVote>(body).unwrap();

        assert_eq!(
            client
                .post_vote(1234, VoteMethod::Set, VoteDir::Up)
                .await
                .unwrap(),
            expected
        );
    }

    #[tokio::test]
    async fn post_favorite() {
        let mut client = Client::new(&mockito::server_url(), b"rs621/unit_test").unwrap();
        client.login("foo".into(), "bar".into());

        let _m = mock(
            "POST",
            Matcher::Exact("/favorites.json?login=foo&api_key=bar".into()),
        )
        .match_body("post_id=3758515")
        .with_body(include_str!("mocked/favorite.json"))
        .create();

        let expected: PostFavorite =
            serde_json::from_str(include_str!("mocked/favorite.json")).unwrap();

        assert_eq!(client.post_favorite(3758515).await.unwrap(), expected,);
    }

    #[tokio::test]
    async fn post_unfavorite() {
        let mut client = Client::new(&mockito::server_url(), b"rs621/unit_test").unwrap();
        client.login("foo".into(), "bar".into());

        let _m = mock(
            "POST",
            Matcher::Exact("/favorites/3758515.json?login=foo&api_key=bar".into()),
        )
        .match_body("_method=delete")
        .create();

        client.post_unfavorite(3758515).await.unwrap();
    }

    #[tokio::test]
    async fn search_ordered() {
        let client = Client::new(&mockito::server_url(), b"rs621/unit_test").unwrap();

        let query = Query::from(&["fluffy", "rating:s", "order:score"][..]);

        let _m = mock(
            "GET",
            Matcher::Exact(format!(
                "/posts.json?limit={}&page=1&tags={}",
                ITER_CHUNK_SIZE, query.url_encoded_tags
            )),
        )
        .with_body(include_str!(
            "mocked/320_page-1_fluffy_rating-s_order-score.json"
        ))
        .create();

        assert_eq!(
            client
                .post_search(query)
                .take(100)
                .try_collect::<Vec<_>>()
                .await
                .unwrap(),
            serde_json::from_str::<Vec<Post>>(include_str!(
                "mocked/320_page-1_fluffy_rating-s_order-score.json"
            ))
            .unwrap()
            .into_iter()
            .take(100)
            .collect::<Vec<_>>()
        );
    }

    #[tokio::test]
    async fn search_above_limit_ordered() {
        let client = Client::new(&mockito::server_url(), b"rs621/unit_test").unwrap();

        let query = Query::from(&["fluffy", "rating:s", "order:score"][..]);
        const PAGES: [&str; 2] = [
            include_str!("mocked/320_page-1_fluffy_rating-s_order-score.json"),
            include_str!("mocked/320_page-2_fluffy_rating-s_order-score.json"),
        ];

        let _m = [
            mock(
                "GET",
                Matcher::Exact(format!(
                    "/posts.json?limit={}&page=1&tags={}",
                    ITER_CHUNK_SIZE, query.url_encoded_tags
                )),
            )
            .with_body(PAGES[0])
            .create(),
            mock(
                "GET",
                Matcher::Exact(format!(
                    "/posts.json?limit={}&page=2&tags={}",
                    ITER_CHUNK_SIZE, query.url_encoded_tags
                )),
            )
            .with_body(PAGES[1])
            .create(),
        ];

            client
                .post_search(query.clone())
                .take(400)
                .try_collect::<Vec<_>>()
                .await
                .unwrap();
        assert_eq!(
            client
                .post_search(query)
                .take(400)
                .try_collect::<Vec<_>>()
                .await
                .unwrap(),
            serde_json::from_str::<Vec<_>>(PAGES[0])
                .unwrap()
                .into_iter()
                .chain(
                    serde_json::from_str::<Vec<_>>(PAGES[1])
                        .unwrap()
                        .into_iter()
                )
                .take(400)
                .collect::<Vec<_>>()
        );
    }

    #[tokio::test]
    async fn search_before_id() {
        let client = Client::new(&mockito::server_url(), b"rs621/unit_test").unwrap();

        let query = Query::from(&["fluffy", "rating:s"][..]);
        let response_json = include_str!("mocked/320_fluffy_rating-s_before-6941345.json");
        let response: Vec<Post> = serde_json::from_str(response_json).unwrap();
        let expected: Vec<_> = response.into_iter().take(80).collect();

        let _m = mock(
            "GET",
            Matcher::Exact(format!(
                "/posts.json?limit={}&page=b2269211&tags={}",
                ITER_CHUNK_SIZE, query.url_encoded_tags
            )),
        )
        .with_body(response_json)
        .create();

        assert_eq!(
            client
                .post_search_from_page(query, Cursor::Before(2269211))
                .take(80)
                .try_collect::<Vec<_>>()
                .await
                .unwrap(),
            expected
        );
    }

    #[tokio::test]
    async fn search_above_limit() {
        let client = Client::new(&mockito::server_url(), b"rs621/unit_test").unwrap();

        let query = Query::from(&["fluffy", "rating:s"][..]);
        let responses_json: [&str; 2] = [
            include_str!("mocked/320_fluffy_rating-s.json"),
            include_str!("mocked/320_fluffy_rating-s_before-6941345.json"),
        ];
        let mut responses: [Option<Vec<Post>>; 2] = [
            Some(serde_json::from_str(responses_json[0]).unwrap()),
            Some(serde_json::from_str(responses_json[1]).unwrap()),
        ];
        let expected: Vec<_> = responses[0]
            .take()
            .unwrap()
            .into_iter()
            .chain(responses[1].take().unwrap().into_iter())
            .take(400)
            .collect();

        let _m = [
            mock(
                "GET",
                Matcher::Exact(format!(
                    "/posts.json?limit={}&page=1&tags={}",
                    ITER_CHUNK_SIZE, query.url_encoded_tags
                )),
            )
            .with_body(responses_json[0])
            .create(),
            mock(
                "GET",
                Matcher::Exact(format!(
                    "/posts.json?limit={}&page=b6941345&tags={}",
                    ITER_CHUNK_SIZE, query.url_encoded_tags
                )),
            )
            .with_body(responses_json[1])
            .create(),
        ];

        assert_eq!(
            client
                .post_search(query)
                .take(400)
                .try_collect::<Vec<_>>()
                .await
                .unwrap(),
            expected
        );
    }

    #[tokio::test]
    async fn search_no_result() {
        let client = Client::new(&mockito::server_url(), b"rs621/unit_test").unwrap();

        let query = Query::from(&["fluffy", "rating:s"][..]);
        let response = "[]";

        let _m = mock(
            "GET",
            Matcher::Exact(format!(
                "/posts.json?limit={}&page=1&tags={}",
                ITER_CHUNK_SIZE, query.url_encoded_tags
            )),
        )
        .with_body(response)
        .create();

        assert_eq!(
            client
                .post_search(query)
                .take(5)
                .try_collect::<Vec<_>>()
                .await
                .unwrap(),
            vec![]
        );
    }

    #[tokio::test]
    async fn search_simple() {
        let client = Client::new(&mockito::server_url(), b"rs621/unit_test").unwrap();

        let query = Query::from(&["fluffy", "rating:s"][..]);
        let response_json = include_str!("mocked/320_fluffy_rating-s.json");
        let response: Vec<_> = serde_json::from_str(response_json).unwrap();
        let expected: Vec<_> = response.into_iter().take(5).collect();

        let _m = mock(
            "GET",
            Matcher::Exact(format!(
                "/posts.json?limit={}&page=1&tags={}",
                ITER_CHUNK_SIZE, query.url_encoded_tags
            )),
        )
        .with_body(response_json)
        .create();

        assert_eq!(
            client
                .post_search(query)
                .take(5)
                .try_collect::<Vec<_>>()
                .await
                .unwrap(),
            expected
        );
    }

    #[tokio::test]
    async fn get_posts_by_id() {
        let client = Client::new(&mockito::server_url(), b"rs621/unit_test").unwrap();

        let response_json = include_str!("mocked/id_8595_535_2105_1470.json");
        let expected: Vec<Post> = serde_json::from_str(response_json).unwrap();

        let _m = mock("GET", "/posts.json?tags=id%3A8595,535,2105,1470")
            .with_body(response_json)
            .create();

        assert_eq!(
            client
                .get_posts(&[8595, 535, 2105, 1470])
                .try_collect::<Vec<_>>()
                .await
                .unwrap(),
            expected,
        );
    }

    #[tokio::test]
    async fn get_posts_video() {
        let client = Client::new(&mockito::server_url(), b"rs621/unit_test").unwrap();

        let response_json = include_str!("mocked/id_6278848.json");
        let expected: Vec<Post> = serde_json::from_str(response_json).unwrap();

        let _m = mock("GET", "/posts.json?tags=id%3A6278848")
            .with_body(response_json)
            .create();

        assert_eq!(
            client
                .get_posts(&[6278848])
                .try_collect::<Vec<_>>()
                .await
                .unwrap(),
            expected,
        );
    }
}
